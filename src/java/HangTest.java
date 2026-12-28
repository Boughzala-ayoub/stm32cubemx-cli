import java.net.URI;
import java.net.http.*;
import javax.swing.*;
import javax.swing.event.*;
import javax.swing.text.*;

/**
 * Checks that the helper keeps new windows quiet without harm to CubeMX. Then it makes two threads wait for each other
 * as CubeMX does, and checks that the helper gets them out of it:
 * java -javaagent:helper.jar=port=47811,token=x HangTest.java. Without the helper it hangs and says WRONG.
 */
public class HangTest {
    public static void main(String[] args) throws Exception {
        JLabel label = new JLabel("MHz");
        SwingUtilities.invokeAndWait(() -> {
            JFrame f = new JFrame("HangTest");
            f.add(label);
            f.pack();
            f.setFocusableWindowState(false);
            f.setVisible(true);
        });
        pause(1000); // the helper is in place with the first window
        // with a listener for these events a wrong counter in CubeMX stops it in the middle of opening a project
        boolean harmless = java.awt.Toolkit.getDefaultToolkit().getAWTEventListeners(java.awt.AWTEvent.HIERARCHY_EVENT_MASK).length == 0;
        JDialog dialog = new JDialog();
        boolean quiet = !dialog.isAutoRequestFocus(); // a window that opens now does not take the keyboard
        sign("");
        boolean normal = dialog.isAutoRequestFocus(); // the user works alone again
        sign("test");
        quiet &= !dialog.isAutoRequestFocus(); // before the first click of the AI
        sign("");
        System.out.println("no hierarchy listener: " + harmless + ", windows are quiet: " + quiet + ", and normal afterwards: " + normal);
        boolean rows = rowsInView();
        System.out.println("what is out of view is known: " + rows);
        PlainDocument text = new PlainDocument();
        int[] steps = {0};
        text.addDocumentListener(new DocumentListener() {
            // the text is locked for writing here
            public void insertUpdate(DocumentEvent e) {
                for (int i = 0; i < 20; i++) {
                    SwingUtilities.invokeLater(() -> {
                        synchronized (label.getTreeLock()) { // the two locks that painting a text field takes
                            text.readLock();
                            text.readUnlock();
                        }
                    });
                    pause(60);
                    label.setFont(label.getFont().deriveFont(10f + i)); // wants the first of them
                    steps[0]++;
                }
            }
            public void removeUpdate(DocumentEvent e) {}
            public void changedUpdate(DocumentEvent e) {}
        });
        Thread worker = new Thread(() -> {
            try {
                text.insertString(0, "160", null);
            } catch (BadLocationException e) {
                throw new IllegalStateException(e);
            }
        });
        worker.setDaemon(true);
        long begun = System.currentTimeMillis();
        worker.start();
        worker.join(20_000);
        long took = System.currentTimeMillis() - begun;
        boolean[] alive = {false};
        SwingUtilities.invokeLater(() -> alive[0] = true);
        pause(1000);
        boolean ok = harmless && quiet && normal && rows && !worker.isAlive() && alive[0] && steps[0] == 20;
        System.out.println((ok ? "ok" : "WRONG") + ": " + steps[0] + " of 20 steps, " + took + " ms");
        Runtime.getRuntime().halt(ok ? 0 : 1);
    }

    static void sign(String text) throws Exception {
        ask("sign?seconds=20&text=" + text);
        SwingUtilities.invokeAndWait(() -> {}); // what the helper has put in the queue is done
    }

    static String ask(String what) throws Exception {
        var ask = HttpRequest.newBuilder(URI.create("http://127.0.0.1:47811/" + what)).header("X-Token", "x").build();
        return HttpClient.newHttpClient().send(ask, HttpResponse.BodyHandlers.ofString()).body();
    }

    /** Fifty rows in a pane for two and a bit: a row whose middle is hidden is not there, and the table ends with its pane. */
    static boolean rowsInView() throws Exception {
        JTable table = new JTable(50, 1);
        JFrame f = new JFrame("Rows");
        SwingUtilities.invokeAndWait(() -> {
            table.setRowHeight(20);
            for (int i = 0; i < 50; i++) table.setValueAt("row" + i, i, 0);
            table.setPreferredScrollableViewportSize(new java.awt.Dimension(200, 48));
            f.add(new JScrollPane(table));
            f.pack();
            f.setVisible(true);
        });
        pause(500);
        String seen = ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows");
        boolean ok = seen.contains("\"row1\"") && !seen.contains("\"row2\"") && seen.matches("(?s).*\"role\":\"table\"[^}]*\"height\":48}.*")
                && !seen.matches("(?s).*\"role\":\"table\"[^]]*\"hidden\".*");
        // the same with a form in a pane in a pane: what is out of view is hidden, until it is asked for
        JButton far = new JButton("far");
        SwingUtilities.invokeAndWait(() -> {
            JPanel form = new JPanel(null), around = new JPanel(null);
            form.setPreferredSize(new java.awt.Dimension(150, 900));
            far.setBounds(20, 700, 90, 20);
            form.add(far);
            JScrollPane inner = new JScrollPane(form);
            inner.setBounds(0, 300, 180, 200);
            around.setPreferredSize(new java.awt.Dimension(180, 600));
            around.add(inner);
            f.setContentPane(new JScrollPane(around));
            f.revalidate();
        });
        pause(500);
        String hidden = "(?s).*\"far\"[^]]*\"hidden\".*";
        ok &= far.isShowing() && ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows").matches(hidden);
        java.awt.Point p = far.getLocationOnScreen();
        ask("show?x=" + p.x + "&y=" + p.y + "&width=90&height=20");
        SwingUtilities.invokeAndWait(() -> {});
        ok &= !ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows").matches(hidden);
        ok &= far.getVisibleRect().height == 20;
        // the list of tasks is long and reaches under the list of queues
        JTable tasks = new JTable(50, 1), queues = new JTable(50, 1);
        JComboBox<String> wide = new JComboBox<>(new String[] {"wide"});
        SwingUtilities.invokeAndWait(() -> {
            JPanel both = new JPanel(null), form = new JPanel(null);
            JScrollPane top = new JScrollPane(tasks), low = new JScrollPane(queues), side = new JScrollPane(form);
            top.setBounds(0, 0, 180, 100);
            low.setBounds(0, 110, 180, 100);
            side.setBounds(0, 220, 180, 60);
            form.setPreferredSize(new java.awt.Dimension(900, 30));
            wide.setBounds(0, 0, 800, 20);
            form.add(wide);
            both.setPreferredSize(new java.awt.Dimension(180, 290));
            both.add(top);
            both.add(low);
            both.add(side);
            f.setContentPane(both);
            f.pack();
        });
        pause(500);
        showCell(queues, 20, 0);
        p = wide.getLocationOnScreen();
        ask("show?x=" + p.x + "&y=" + p.y + "&width=800&height=20");
        SwingUtilities.invokeAndWait(() -> {});
        ok &= inView(queues, 20, 0) && tasks.getVisibleRect().y == 0 && wide.getVisibleRect().contains(400, 10);
        // both in a pane that shows only one of them
        SwingUtilities.invokeAndWait(() -> {
            JPanel both = new JPanel(null);
            JScrollPane top = new JScrollPane(tasks), low = new JScrollPane(queues);
            top.setBounds(0, 0, 180, 150);
            low.setBounds(0, 160, 180, 150);
            both.setPreferredSize(new java.awt.Dimension(180, 310));
            both.add(top);
            both.add(low);
            JScrollPane around = new JScrollPane(both);
            around.setPreferredSize(new java.awt.Dimension(200, 130));
            f.setContentPane(around);
            f.pack();
        });
        pause(500);
        for (JTable t : new JTable[] {queues, tasks, queues}) {
            showCell(t, 30, 0);
            ok &= inView(t, 30, 0);
        }
        // a pane that was scrolled to the side: the names are hidden and come back when asked for, and so does the last column
        JTable table2 = new JTable(5, 2);
        JScrollPane pane = new JScrollPane(table2);
        SwingUtilities.invokeAndWait(() -> {
            table2.setAutoResizeMode(JTable.AUTO_RESIZE_OFF);
            for (int i = 0; i < 2; i++) table2.getColumnModel().getColumn(i).setPreferredWidth(150);
            table2.setValueAt("name", 1, 0);
            table2.setValueAt("other", 1, 1);
            table2.setPreferredScrollableViewportSize(new java.awt.Dimension(200, 90));
            f.setContentPane(pane);
            f.pack();
            pane.getViewport().setViewPosition(new java.awt.Point(100, 0));
        });
        pause(500);
        String away = "(?s).*\"name\":\"name\"[^]]*\"hidden\".*", right = "(?s).*\"name\":\"other\"[^]]*\"hidden\".*";
        seen = ask("snapshot?include_tables=1&interactive_only=0&window_title=Rows");
        ok &= seen.matches(away) && !seen.matches(right);
        // its place is no wider than the pane, but as high as all its rows
        p = pane.getViewport().getLocationOnScreen();
        ok &= seen.contains("\"table_rect\":{\"x\":" + p.x + ",\"y\":" + table2.getLocationOnScreen().y + ",\"width\":" + pane.getViewport().getWidth() + ",\"height\":" + table2.getHeight() + "}");
        showCell(table2, 1, 0);
        seen = ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows");
        ok &= inView(table2, 1, 0) && !seen.matches(away) && seen.matches(right);
        showCell(table2, 1, 1);
        ok &= inView(table2, 1, 1);
        // a row of a tree is there when its middle is in view, whatever covers the rest
        JTree tree = new JTree(new Object[] {"leaf0", "leaf1", "leaf2", "leaf3", "leaf4"});
        tree.setRowHeight(20);
        for (int height : new int[] {64, 71, 78}) {
            SwingUtilities.invokeAndWait(() -> {
                JScrollPane in = new JScrollPane(tree);
                in.setPreferredSize(new java.awt.Dimension(150, height));
                f.setContentPane(in);
                f.pack();
            });
            pause(300);
            seen = ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows");
            for (int i = 0; i < 5; i++) ok &= seen.contains("\"leaf" + i + "\"") == (20 * i + 10 < tree.getVisibleRect().height);
        }
        // two groups with one name: the headings above tell them apart
        javax.swing.tree.DefaultMutableTreeNode root = new javax.swing.tree.DefaultMutableTreeNode("root");
        for (String half : new String[] {"FS", "HS"}) {
            javax.swing.tree.DefaultMutableTreeNode top = new javax.swing.tree.DefaultMutableTreeNode(half), group = new javax.swing.tree.DefaultMutableTreeNode("HID");
            group.add(new javax.swing.tree.DefaultMutableTreeNode(half + "key"));
            top.add(group);
            root.add(top);
        }
        SwingUtilities.invokeAndWait(() -> {
            JTree groups = new JTree(root);
            groups.setRootVisible(false);
            for (int i = 0; i < groups.getRowCount(); i++) groups.expandRow(i);
            f.setContentPane(groups);
            f.pack();
        });
        pause(300);
        seen = ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows");
        for (String half : new String[] {"FS", "HS"}) ok &= seen.contains("\"col_header\":\"" + half + " > HID\",\"row_label\":\"" + half + "key\"");
        SwingUtilities.invokeAndWait(f::dispose);
        return ok;
    }

    static void showCell(JTable table, int row, int col) throws Exception {
        String said = ask("show?table=" + System.identityHashCode(table) + "&row=" + row + "&col=" + col);
        if (!said.contains("true")) System.out.println(said);
        SwingUtilities.invokeAndWait(() -> {});
    }

    static boolean inView(JTable table, int row, int col) {
        return table.getVisibleRect().contains(table.getCellRect(row, col, false));
    }

    static void pause(int ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            throw new IllegalStateException(e);
        }
    }
}
