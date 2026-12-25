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
        boolean ok = harmless && quiet && normal && !worker.isAlive() && alive[0] && steps[0] == 20;
        System.out.println((ok ? "ok" : "WRONG") + ": " + steps[0] + " of 20 steps, " + took + " ms");
        Runtime.getRuntime().halt(ok ? 0 : 1);
    }

    static void sign(String text) throws Exception {
        var ask = HttpRequest.newBuilder(URI.create("http://127.0.0.1:47811/sign?seconds=20&text=" + text)).header("X-Token", "x").build();
        HttpClient.newHttpClient().send(ask, HttpResponse.BodyHandlers.discarding());
        SwingUtilities.invokeAndWait(() -> {}); // what the helper has put in the queue is done
    }

    static void pause(int ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            throw new IllegalStateException(e);
        }
    }
}
