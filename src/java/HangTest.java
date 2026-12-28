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
        boolean ok = seen.contains("\"row1\"") && !seen.contains("\"row2\"") && seen.matches("(?s).*\"role\":\"table\"[^}]*\"height\":48}.*");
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
        ask("show?exact=1&x=" + p.x + "&y=" + p.y + "&width=90&height=20");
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
        p = queues.getLocationOnScreen();
        ask("show?x=" + (p.x + 5) + "&y=" + (p.y + 20 * queues.getRowHeight()) + "&width=10&height=" + queues.getRowHeight());
        p = wide.getLocationOnScreen();
        ask("show?exact=1&x=" + p.x + "&y=" + p.y + "&width=800&height=20");
        SwingUtilities.invokeAndWait(() -> {});
        ok &= queues.getVisibleRect().contains(5, 20 * queues.getRowHeight() + 8) && wide.getVisibleRect().contains(400, 10);
        // a pane that was scrolled to the side: the names are out of view and come back with their row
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
        seen = ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows");
        ok &= !seen.contains("\"name\":\"name\"") && seen.contains("\"name\":\"other\"");
        p = pane.getLocationOnScreen();
        ask("show?x=" + (p.x + 40) + "&y=" + (table2.getLocationOnScreen().y + table2.getRowHeight()) + "&width=10&height=" + table2.getRowHeight());
        SwingUtilities.invokeAndWait(() -> {});
        ok &= ask("snapshot?include_tables=0&interactive_only=0&window_title=Rows").contains("\"name\":\"name\"");
        SwingUtilities.invokeAndWait(f::dispose);
        return ok;
    }

    static void pause(int ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            throw new IllegalStateException(e);
        }
    }
}
