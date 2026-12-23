import java.awt.KeyboardFocusManager;
import java.net.URI;
import java.net.http.*;
import javax.swing.*;

/**
 * Windows only. While the AI works, a window behind other windows gives its fields the focus and does not ask for the
 * front; afterwards Java knows that it has no keyboard. Run it from a terminal and leave that in front:
 * java -javaagent:helper.jar=port=47811,token=x --add-opens java.desktop/sun.awt.windows=ALL-UNNAMED FrontTest.java
 */
public class FrontTest {
    static JFrame frame;
    static JDialog dialog;
    static JTextField field = new JTextField(20), other = new JTextField(20), inDialog = new JTextField(20);
    static boolean ok = true;

    public static void main(String[] args) throws Exception {
        SwingUtilities.invokeAndWait(() -> {
            frame = new JFrame("FrontTest");
            JPanel panel = new JPanel();
            panel.add(field);
            panel.add(other);
            frame.add(panel);
            frame.pack();
            frame.setAutoRequestFocus(false);
            frame.setVisible(true);
        });
        Thread.sleep(1000); // the helper is in place with the first window
        sign("test");
        asks("a field", other);
        SwingUtilities.invokeLater(() -> {
            dialog = new JDialog(frame, "a dialog", true);
            dialog.add(inDialog);
            dialog.pack();
            dialog.setVisible(true);
        });
        Thread.sleep(500);
        asks("a field in a dialog", inDialog);
        SwingUtilities.invokeLater(() -> dialog.dispose());
        Thread.sleep(500);
        asks("a field after the dialog", field);
        sign("");
        Thread.sleep(500);
        check("no field when the AI is done", KeyboardFocusManager.getCurrentKeyboardFocusManager().getFocusOwner() == null);
        Runtime.getRuntime().halt(ok ? 0 : 1);
    }

    static void asks(String what, JTextField f) throws Exception {
        SwingUtilities.invokeLater(f::requestFocus);
        Thread.sleep(500);
        var front = Class.forName("sun.awt.windows.WKeyboardFocusManagerPeer").getDeclaredMethod("getNativeFocusedWindow");
        front.setAccessible(true);
        check(what, f.isFocusOwner() && front.invoke(null) == null);
    }

    static void check(String what, boolean good) {
        System.out.println((good ? "ok: " : "WRONG: ") + what);
        ok &= good;
    }

    static void sign(String text) throws Exception {
        var ask = HttpRequest.newBuilder(URI.create("http://127.0.0.1:47811/sign?seconds=20&text=" + text)).header("X-Token", "x").build();
        HttpClient.newHttpClient().send(ask, HttpResponse.BodyHandlers.discarding());
    }
}
