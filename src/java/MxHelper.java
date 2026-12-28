import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;

import javax.imageio.ImageIO;
import javax.swing.AbstractButton;
import javax.swing.JCheckBox;
import javax.swing.JComboBox;
import javax.swing.JComponent;
import javax.swing.JDialog;
import javax.swing.JFrame;
import javax.swing.JLabel;
import javax.swing.JList;
import javax.swing.JMenu;
import javax.swing.JMenuBar;
import javax.swing.JMenuItem;
import javax.swing.JPopupMenu;
import javax.swing.JProgressBar;
import javax.swing.JRadioButton;
import javax.swing.JScrollPane;
import javax.swing.JSlider;
import javax.swing.JSpinner;
import javax.swing.JTabbedPane;
import javax.swing.JTable;
import javax.swing.JToggleButton;
import javax.swing.JTree;
import javax.swing.JViewport;
import javax.swing.JWindow;
import javax.swing.ListModel;
import javax.swing.MenuElement;
import javax.swing.MenuSelectionManager;
import javax.swing.SwingUtilities;
import javax.swing.table.JTableHeader;
import javax.swing.table.TableCellRenderer;
import javax.swing.table.TableColumn;
import javax.swing.text.JTextComponent;
import javax.swing.tree.TreeCellRenderer;
import javax.swing.tree.TreePath;
import java.awt.AWTEvent;
import java.awt.Component;
import java.awt.Container;
import java.awt.Dialog;
import java.awt.Dimension;
import java.awt.EventQueue;
import java.awt.Frame;
import java.awt.Graphics2D;
import java.awt.GraphicsConfiguration;
import java.awt.KeyboardFocusManager;
import java.awt.Point;
import java.awt.Rectangle;
import java.awt.Toolkit;
import java.awt.Window;
import java.awt.event.InputEvent;
import java.awt.event.KeyEvent;
import java.awt.event.MouseEvent;
import java.awt.event.MouseWheelEvent;
import java.awt.geom.AffineTransform;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.lang.instrument.Instrumentation;
import java.lang.management.ManagementFactory;
import java.lang.management.ThreadInfo;
import java.lang.management.ThreadMXBean;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/**
 * The part of stm32mx that runs inside STM32CubeMX.
 *
 * It reads what is on the screen and gives CubeMX clicks and keys as Java events, the same events a real mouse
 * makes. So the user's own mouse and keyboard stay free, CubeMX can lie behind other windows, and it is the same
 * on Windows, Linux and macOS. It uses java.awt and javax.swing only, never CubeMX's own classes, and it listens
 * on 127.0.0.1 only, for who knows its token.
 */
public final class MxHelper {

    private static final AtomicBoolean STARTED = new AtomicBoolean(false);
    private static volatile HttpServer SERVER;
    private static volatile String AUTH_TOKEN = "";
    private static volatile int BOUND_PORT = 0;

    private static final int MAX_ELEMENTS_DEFAULT = 800;
    private static final int MAX_TABLE_ROWS_DEFAULT = 80;
    private static final int MAX_TABLE_COLS_DEFAULT = 24;
    private static final int MAX_COMBO_ITEMS = 120;
    private static final int MAX_TREE_ROWS = 120;
    private static final int MAX_STRING_LEN = 400;
    private static final int MAX_HTML_LEN = 1200;

    public static void premain(String agentArgs, Instrumentation inst) {
        openAwt(inst);
        stayBehind(60_000_000_000L);
        startFromArgs(agentArgs);
    }

    public static void agentmain(String agentArgs, Instrumentation inst) {
        openAwt(inst);
        if (!STARTED.get()) {
            stayBehind(0);
            SwingUtilities.invokeLater(MxHelper::readyQueue);
        }
        startFromArgs(agentArgs);
    }

    /** isModalBlocked is not public. CubeMX opens java.awt itself on Windows; this does it on every system. */
    private static void openAwt(Instrumentation inst) {
        try {
            Set<Module> me = Set.of(MxHelper.class.getModule());
            inst.redefineModule(Window.class.getModule(), Set.of(), Map.of("sun.awt", me, "java.awt.peer", me),
                    Map.of("java.awt", me, "javax.swing", me, "sun.swing", me), Set.of(), Map.of());
        } catch (Throwable ignored) {
        }
    }

    private static volatile long startedNs = System.nanoTime();

    private static boolean atWork() {
        return System.nanoTime() < startedNs || !signText.isEmpty();
    }

    /** Java believes that a CubeMX window has the keyboard, but Windows gives it to another program. */
    private static volatile boolean pretends = false;
    private static boolean lettingGo = false;
    private static volatile java.util.concurrent.Callable<Object> inFront = () -> null;

    private static boolean behind() {
        try {
            return inFront.call() == null;
        } catch (Exception e) {
            return false;
        }
    }

    private interface Hook {
        Object call(java.lang.reflect.Method method, Object[] args) throws Throwable;
    }

    private static Object wrap(Class<?> type, Hook hook) {
        return java.lang.reflect.Proxy.newProxyInstance(MxHelper.class.getClassLoader(), new Class<?>[] {type}, (me, method, args) -> {
            try {
                return hook.call(method, args);
            } catch (java.lang.reflect.InvocationTargetException e) {
                throw e.getCause();
            }
        });
    }

    /**
     * CubeMX asks for the focus all the time, and on Windows Java then asks the system to put the window in front: the user
     * loses the keyboard, or the taskbar button blinks and a hidden taskbar comes out and stays. Java does not ask when the
     * window has the keyboard already. So while the AI works behind other windows, Java is told that it has.
     */
    private static void leaveTheFront() {
        try {
            String asks = Class.forName("sun.awt.windows.WComponentPeer").getName(); // only Windows has it
            KeyboardFocusManager manager = KeyboardFocusManager.getCurrentKeyboardFocusManager();
            java.lang.reflect.Field field = KeyboardFocusManager.class.getDeclaredField("peer");
            field.setAccessible(true);
            Object system = field.get(manager);
            Class<?> face = Class.forName("java.awt.peer.KeyboardFocusManagerPeer");
            java.lang.reflect.Method window = face.getMethod("getCurrentFocusedWindow");
            inFront = () -> window.invoke(system);
            java.lang.reflect.Field list = KeyboardFocusManager.class.getDeclaredField("heavyweightRequests");
            list.setAccessible(true);
            java.util.Collection<?> waiting = (java.util.Collection<?>) list.get(null);
            java.lang.reflect.Field none = Class.forName("java.awt.KeyboardFocusManager$HeavyweightFocusRequest").getDeclaredField("CLEAR_GLOBAL_FOCUS_OWNER");
            none.setAccessible(true);
            Object clear = none.get(null);
            field.set(manager, wrap(face, (method, args) -> {
                if (method.getName().startsWith("getCurrentFocus") && atWork() && behind()) {
                    pretends = true;
                    if (manager.getFocusOwner() == null) {
                        synchronized (waiting) { // "no field has the focus" is true already; Java would wait for ever to see it happen
                            waiting.removeIf(request -> request == clear);
                        }
                    }
                    return keyWindow();
                }
                return method.invoke(system, args);
            }));
            // and a request from any other window of CubeMX is refused
            Class<?> holder = Class.forName("sun.awt.AWTAccessor"), type = Class.forName("sun.awt.AWTAccessor$ComponentAccessor");
            Object own = holder.getMethod("getComponentAccessor").invoke(null);
            StackWalker stack = StackWalker.getInstance();
            holder.getMethod("setComponentAccessor", type).invoke(null, wrap(type, (method, args) -> {
                if (method.getName().equals("getPeer") && args[0] instanceof Window && atWork()
                        && stack.walk(s -> s.limit(12).anyMatch(f -> f.getMethodName().equals("requestFocus") && f.getClassName().equals(asks)))
                        && behind()) {
                    return null;
                }
                return method.invoke(own, args);
            }));
        } catch (Throwable ignored) {
        }
    }

    /**
     * Java forgets the window that it believes to have the keyboard: when that one is closed, when the AI is done, and when
     * the user comes to CubeMX.
     */
    private static void stopPretending(boolean always) {
        if (!pretends || lettingGo) return;
        Window w = KeyboardFocusManager.getCurrentKeyboardFocusManager().getFocusedWindow();
        if (always) pretends = false;
        if (w == null || !always && w.isShowing()) return;
        lettingGo = true; // Java sends the news to the fields through our queue again
        try {
            w.dispatchEvent(new java.awt.event.WindowEvent(w, java.awt.event.WindowEvent.WINDOW_LOST_FOCUS));
        } catch (RuntimeException ignored) { // from CubeMX's own code
        } finally {
            lettingGo = false;
        }
    }

    private static final Set<Window> quiet = java.util.Collections.newSetFromMap(java.util.Collections.synchronizedMap(new java.util.WeakHashMap<>()));

    /** While the AI works, and while a CubeMX that it started comes up, windows open without taking the keyboard. */
    private static void tendFocus(Window w) {
        synchronized (quiet) { // a window may be made in any thread
            if (atWork()) {
                if (w.isAutoRequestFocus()) {
                    quiet.add(w);
                    w.setAutoRequestFocus(false);
                }
            } else if (quiet.remove(w)) {
                w.setAutoRequestFocus(true); // the user works here now
            }
        }
    }

    /**
     * A new window gets its first part before it is shown. Never listen for hierarchy events here: Java then goes through
     * the parts of a window by a counter that can be wrong in CubeMX, fails, and CubeMX stops in the middle of opening
     * a project or shows an empty page.
     */
    private static void stayBehind(long startNs) {
        startedNs = System.nanoTime() + startNs;
        Toolkit.getDefaultToolkit().addAWTEventListener(e -> {
            if (e.getID() != java.awt.event.ContainerEvent.COMPONENT_ADDED || !(e.getSource() instanceof Window)) return;
            if (!queueReady) SwingUtilities.invokeLater(MxHelper::readyQueue); // from the first window on
            tendFocus((Window) e.getSource());
        }, AWTEvent.CONTAINER_EVENT_MASK);
    }

    private static void startFromArgs(String agentArgs) {
        Map<String, String> opts = parseAgentArgs(agentArgs);
        String given = opts.getOrDefault("token", "");
        final String token = given.isEmpty() ? new java.math.BigInteger(130, new java.security.SecureRandom()).toString(32) : given;
        String infoFile = opts.getOrDefault("info", "");
        int requestedPort = 0;
        try {
            requestedPort = Integer.parseInt(opts.getOrDefault("port", "0"));
        } catch (NumberFormatException ignored) {
            requestedPort = 0;
        }

        if (!STARTED.compareAndSet(false, true)) {
            // Already started (e.g. re-attach): update info file with live port/token if requested.
            if (!infoFile.isEmpty() && BOUND_PORT > 0) {
                writeInfoFile(infoFile, BOUND_PORT, AUTH_TOKEN);
            }
            return;
        }

        AUTH_TOKEN = token;
        String closed = opts.getOrDefault("closed", "");
        if (!closed.isEmpty()) {
            // closed in the normal way: by the user. After a crash or a kill this does not run.
            Runtime.getRuntime().addShutdownHook(new Thread(() -> {
                try {
                    Files.writeString(Path.of(closed), token);
                } catch (Throwable ignored) {
                }
            }));
        }
        final int bindPort = Math.max(0, requestedPort);
        final String finalInfoFile = infoFile;

        Thread boot = new Thread(() -> {
            try {
                InetSocketAddress addr = new InetSocketAddress(InetAddress.getLoopbackAddress(), bindPort);
                HttpServer srv = HttpServer.create(addr, 16);
                srv.createContext("/ping", MxHelper::handlePing);
                srv.createContext("/edt-idle", MxHelper::handleEdtIdle);
                srv.createContext("/snapshot", MxHelper::handleSnapshot);
                srv.createContext("/focused", MxHelper::handleFocused);
                srv.createContext("/click", MxHelper::handleClick);
                srv.createContext("/drag", MxHelper::handleDrag);
                srv.createContext("/scroll", MxHelper::handleScroll);
                srv.createContext("/show", MxHelper::handleShow);
                srv.createContext("/unfold", MxHelper::handleUnfold);
                srv.createContext("/refresh", MxHelper::handleRefresh);
                srv.createContext("/type", MxHelper::handleType);
                srv.createContext("/paste", MxHelper::handlePaste);
                srv.createContext("/keys", MxHelper::handleKeys);
                srv.createContext("/shot", MxHelper::handleShot);
                srv.createContext("/sign", MxHelper::handleSign);
                srv.createContext("/window", MxHelper::handleWindow);
                srv.createContext("/exit", MxHelper::handleExit);
                srv.setExecutor(Executors.newCachedThreadPool(r -> {
                    Thread t = new Thread(r, "stm32mx-helper-http");
                    t.setDaemon(true);
                    return t;
                }));
                srv.start();
                SERVER = srv;
                BOUND_PORT = srv.getAddress().getPort();
                if (!finalInfoFile.isEmpty()) {
                    writeInfoFile(finalInfoFile, BOUND_PORT, AUTH_TOKEN);
                }
            } catch (Throwable t) {
                // Never interfere with STM32CubeMX startup if observer bind fails.
                STARTED.set(false);
            }
        }, "stm32mx-helper-boot");
        boot.setDaemon(true);
        boot.start();
    }

    private static void writeInfoFile(String infoFile, int port, String token) {
        try {
            StringBuilder sb = new StringBuilder(128);
            sb.append("{\"port\":").append(port)
              .append(",\"pid\":").append(ProcessHandle.current().pid())
              .append(",\"token\":").append(js(token))
              .append("}");
            Files.writeString(Path.of(infoFile), sb.toString(), StandardCharsets.UTF_8);
        } catch (Throwable ignored) {
        }
    }

    private static Map<String, String> parseAgentArgs(String args) {
        Map<String, String> out = new HashMap<>();
        if (args == null || args.isEmpty()) {
            return out;
        }
        for (String pair : args.split(",")) {
            int eq = pair.indexOf('=');
            if (eq > 0) {
                String k = pair.substring(0, eq).trim();
                String v = pair.substring(eq + 1).trim();
                try {
                    v = URLDecoder.decode(v, StandardCharsets.UTF_8);
                } catch (IllegalArgumentException ignored) {
                }
                out.put(k, v);
            }
        }
        return out;
    }

    private static Map<String, String> parseQuery(String query) {
        Map<String, String> out = new HashMap<>();
        if (query == null || query.isEmpty()) {
            return out;
        }
        for (String pair : query.split("&")) {
            int eq = pair.indexOf('=');
            if (eq > 0) {
                String k = URLDecoder.decode(pair.substring(0, eq), StandardCharsets.UTF_8);
                String v = URLDecoder.decode(pair.substring(eq + 1), StandardCharsets.UTF_8);
                out.put(k, v);
            }
        }
        return out;
    }

    private static boolean checkAuth(HttpExchange ex) throws IOException {
        if (AUTH_TOKEN != null && !AUTH_TOKEN.isEmpty()) {
            String hdr = ex.getRequestHeaders().getFirst("X-Token");
            if (!AUTH_TOKEN.equals(hdr)) {
                sendJson(ex, 403, "{\"ok\":false,\"error\":\"forbidden\"}");
                return false;
            }
        }
        return true;
    }

    private static void sendJson(HttpExchange ex, int status, String json) throws IOException {
        byte[] bytes = json.getBytes(StandardCharsets.UTF_8);
        ex.getResponseHeaders().set("Content-Type", "application/json; charset=utf-8");
        ex.getResponseHeaders().set("Cache-Control", "no-store");
        ex.sendResponseHeaders(status, bytes.length);
        try (OutputStream os = ex.getResponseBody()) {
            os.write(bytes);
        }
    }

    private static void handlePing(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        String body = "{\"ok\":true,\"version\":\"3.13\",\"pid\":" + ProcessHandle.current().pid()
                + ",\"port\":" + BOUND_PORT + ",\"user_ms\":" + (System.nanoTime() - userNs) / 1_000_000
                + ",\"touched\":" + touched
                + ",\"freed\":" + freed + ",\"silent_ms\":" + (queueReady ? (System.nanoTime() - aliveNs) / 1_000_000 : 0) + "}";
        sendJson(ex, 200, body);
    }

    private static void handleEdtIdle(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        long t0 = System.nanoTime();
        try {
            if (!SwingUtilities.isEventDispatchThread()) {
                SwingUtilities.invokeAndWait(() -> {
                    // Pure EDT barrier: returns once pending Swing events have drained.
                });
            }
            double ms = (System.nanoTime() - t0) / 1_000_000.0;
            sendJson(ex, 200, "{\"ok\":true,\"edt_wait_ms\":" + fmtNum(ms) + "}");
        } catch (Throwable t) {
            sendJson(ex, 500, "{\"ok\":false,\"error\":" + js(String.valueOf(t)) + "}");
        }
    }

    private static void handleFocused(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        AtomicReference<String> res = new AtomicReference<>("{\"ok\":true,\"focused\":null}");
        try {
            Runnable task = () -> {
                Component owner = keyTarget(); // where our keys go, also when CubeMX is not in front
                if (owner == null || !owner.isShowing()) {
                    res.set("{\"ok\":true,\"focused\":null}");
                    return;
                }
                Rectangle r = screenBounds(owner);
                if (r == null) {
                    res.set("{\"ok\":true,\"focused\":null}");
                    return;
                }
                StringBuilder sb = new StringBuilder(256);
                sb.append("{\"ok\":true,\"focused\":");
                appendBasicElement(sb, owner, r, owner.getParent());
                sb.append("}");
                res.set(sb.toString());
            };
            if (SwingUtilities.isEventDispatchThread()) {
                task.run();
            } else {
                SwingUtilities.invokeAndWait(task);
            }
            sendJson(ex, 200, res.get());
        } catch (Throwable t) {
            sendJson(ex, 500, "{\"ok\":false,\"error\":" + js(String.valueOf(t)) + "}");
        }
    }

    // ---- Hands: clicks and keys as Java events, given to CubeMX itself. The real mouse and keyboard stay free. ----

    /** Our own events, to tell them from what the user does in the window. */
    private static final Set<AWTEvent> OURS = Collections.synchronizedSet(Collections.newSetFromMap(new IdentityHashMap<>()));
    private static volatile long userNs = System.nanoTime() - 3_600_000_000_000L;
    private static volatile boolean touched = false; // the user has worked in this CubeMX
    private static volatile long keepPopupNs = System.nanoTime();
    private static volatile boolean queueReady = false;

    private static final class Queue extends EventQueue {
        @Override
        protected void dispatchEvent(AWTEvent e) {
            int id = e.getID();
            if (!OURS.remove(e)) {
                if (id == MouseEvent.MOUSE_PRESSED || id == MouseEvent.MOUSE_DRAGGED || id == MouseEvent.MOUSE_WHEEL || id == KeyEvent.KEY_PRESSED) {
                    userNs = System.nanoTime();
                    touched = true;
                } else if (System.nanoTime() < keepPopupNs && e.getClass().getName().equals("sun.awt.UngrabEvent")) {
                    return; // the system closes a list at once when its window is not in front
                }
            }
            stopPretending(id == java.awt.event.WindowEvent.WINDOW_GAINED_FOCUS && !behind());
            ui = Thread.currentThread();
            try {
                super.dispatchEvent(e);
            } catch (Error stopped) {
                Thread other = writer;
                if (other == null || !String.valueOf(stopped.getMessage()).contains("read lock")) throw stopped;
                writer = null;
                letGoOn(other);
            }
        }
    }

    private static synchronized void readyQueue() {
        if (!queueReady) {
            Toolkit.getDefaultToolkit().getSystemEventQueue().push(new Queue());
            aliveNs = System.nanoTime();
            queueReady = true;
            leaveTheFront();
            startTending();
            Thread t = new Thread(MxHelper::watch, "stm32mx-helper-watch");
            t.setDaemon(true);
            t.start();
        }
    }

    /** The window thread, the thread that it was in the way of, and when the window last reacted. */
    private static volatile Thread ui, writer;
    private static volatile long aliveNs;
    private static volatile int freed;

    /**
     * CubeMX changes text fields in a background thread while the window thread paints them. Now and then each waits for
     * the other for ever; seen in 6.18 after a frequency was typed. The wait of the window thread can be interrupted: its
     * painting stops with an error, the other thread goes on, and no work is lost.
     */
    private static void watch() {
        ThreadMXBean threads = ManagementFactory.getThreadMXBean();
        boolean[] beat = {true};
        long last = -1;
        while (true) {
            try {
                Thread.sleep(250);
            } catch (InterruptedException e) {
                return;
            }
            if (beat[0]) {
                beat[0] = false;
                SwingUtilities.invokeLater(() -> {
                    aliveNs = System.nanoTime();
                    beat[0] = true;
                });
            }
            Thread window = ui;
            long now = -1;
            if (window != null && window.getState() == Thread.State.WAITING && inDocument(window, "readLock")) {
                ThreadInfo waits = threads.getThreadInfo(window.getId());
                for (ThreadInfo other : threads.getThreadInfo(threads.getAllThreadIds())) {
                    if (waits == null || other == null || other.getThreadState() != Thread.State.BLOCKED || other.getLockOwnerId() != window.getId()) continue;
                    Thread t = byId(other.getThreadId());
                    if (t == null || !inDocument(t, "")) continue;
                    now = waits.getWaitedCount() + other.getBlockedCount();
                    writer = t;
                    break;
                }
            }
            if (now >= 0 && now == last) { // neither has moved since the last look
                window.interrupt();
                freed++;
                now = -1;
            }
            last = now;
        }
    }

    private static Thread byId(long id) {
        for (Thread t : Thread.getAllStackTraces().keySet()) if (t.getId() == id) return t;
        return null;
    }

    private static boolean inDocument(Thread t, String method) {
        for (StackTraceElement at : t.getStackTrace()) {
            if (at.getClassName().equals("javax.swing.text.AbstractDocument") && at.getMethodName().startsWith(method)) return true;
        }
        return false;
    }

    /** Not painting for a moment, so that the other thread gets through and the two do not meet again at its next step. */
    private static void letGoOn(Thread other) {
        for (int i = 0; i < 1000 && inDocument(other, "") && other.getState() != Thread.State.WAITING; i++) {
            try {
                Thread.sleep(10);
            } catch (InterruptedException e) {
                break;
            }
        }
        for (Window w : Window.getWindows()) w.repaint();
    }

    private static boolean blocked(Window w) {
        try {
            java.lang.reflect.Method m = Window.class.getDeclaredMethod("isModalBlocked");
            m.setAccessible(true);
            return (Boolean) m.invoke(w);
        } catch (Throwable t) {
            return false;
        }
    }

    /** The window a real click at this point would reach. */
    private static Window windowAt(int px, int py) {
        Window best = null;
        int bestRank = 0;
        for (Window w : Window.getWindows()) {
            if (w == null || !w.isShowing()) continue;
            Rectangle b = screenBounds(w);
            if (b == null || !b.contains(px, py)) continue;
            int rank = isPopupWindow(w) ? 4 : blocked(w) ? 1 : w instanceof Dialog ? 3 : 2;
            if (rank >= bestRank) {
                best = w;
                bestRank = rank;
            }
        }
        return best;
    }

    private static void post(AWTEvent e) {
        OURS.add(e);
        Toolkit.getDefaultToolkit().getSystemEventQueue().postEvent(e);
    }

    private static void mouse(Window w, int id, int px, int py, int down, int count, int button) {
        Point o = w.getLocationOnScreen();
        int x = px - o.x, y = py - o.y;
        boolean menu = button == MouseEvent.BUTTON3 && id == MouseEvent.MOUSE_RELEASED;
        post(new MouseEvent(w, id, System.currentTimeMillis(), down, x, y, count, menu, button));
    }

    /** The window that gets the keys: an open dialog before the main window. */
    private static Window keyWindow() {
        Window best = null;
        int bestRank = 0;
        for (Window w : Window.getWindows()) {
            if (w == null || !w.isShowing() || isPopupWindow(w) || blocked(w)) continue;
            int rank = w.isFocused() ? 3 : w instanceof Dialog ? 2 : 1;
            if (rank >= bestRank) {
                best = w;
                bestRank = rank;
            }
        }
        return best;
    }

    private static Component keyTarget() {
        Component c = KeyboardFocusManager.getCurrentKeyboardFocusManager().getFocusOwner();
        Window w = keyWindow();
        // the name of the project keeps the focus when its page is hidden: keys sent there rename the project
        if ((c == null || !c.isShowing() || SwingUtilities.getWindowAncestor(c) != w) && w != null) {
            c = w.getMostRecentFocusOwner();
            if (c == null || !c.isShowing() || c == w) c = w instanceof javax.swing.RootPaneContainer ? ((javax.swing.RootPaneContainer) w).getRootPane() : w;
        }
        return c;
    }

    private static void key(int id, int mods, int code, char ch) {
        Component c = keyTarget();
        if (c != null) {
            c.dispatchEvent(new KeyEvent(c, id, System.currentTimeMillis(), mods, code, ch));
        }
    }

    private static void handleClick(HttpExchange ex) throws IOException {
        act(ex, q -> {
            int x = parseInt(q.get("x"), -1), y = parseInt(q.get("y"), -1), clicks = parseInt(q.get("clicks"), 1);
            boolean right = "1".equals(q.get("right"));
            int button = right ? MouseEvent.BUTTON3 : MouseEvent.BUTTON1;
            int down = right ? InputEvent.BUTTON3_DOWN_MASK : InputEvent.BUTTON1_DOWN_MASK;
            Window w = windowAt(x, y);
            if (w == null) return "no window at this point";
            clickedAt = new Point(x - w.getLocationOnScreen().x, y - w.getLocationOnScreen().y);
            clickedWindow = w;
            mouse(w, MouseEvent.MOUSE_MOVED, x, y, 0, 0, MouseEvent.NOBUTTON);
            for (int n = 1; n <= clicks; n++) {
                mouse(w, MouseEvent.MOUSE_PRESSED, x, y, down, n, button);
                mouse(w, MouseEvent.MOUSE_RELEASED, x, y, 0, n, button);
                mouse(w, MouseEvent.MOUSE_CLICKED, x, y, 0, n, button);
            }
            return "";
        });
    }

    private static void handleDrag(HttpExchange ex) throws IOException {
        act(ex, q -> {
            int x = parseInt(q.get("x"), -1), y = parseInt(q.get("y"), -1), x2 = parseInt(q.get("x2"), -1), y2 = parseInt(q.get("y2"), -1);
            Window w = windowAt(x, y);
            if (w == null) return "no window at this point";
            int down = InputEvent.BUTTON1_DOWN_MASK;
            mouse(w, MouseEvent.MOUSE_MOVED, x, y, 0, 0, MouseEvent.NOBUTTON);
            mouse(w, MouseEvent.MOUSE_PRESSED, x, y, down, 1, MouseEvent.BUTTON1);
            for (int i = 1; i <= 10; i++) {
                mouse(w, MouseEvent.MOUSE_DRAGGED, x + (x2 - x) * i / 10, y + (y2 - y) * i / 10, down, 1, MouseEvent.NOBUTTON);
            }
            mouse(w, MouseEvent.MOUSE_RELEASED, x2, y2, 0, 1, MouseEvent.BUTTON1);
            return "";
        });
    }

    private static void handleScroll(HttpExchange ex) throws IOException {
        act(ex, q -> {
            int px = parseInt(q.get("x"), -1), py = parseInt(q.get("y"), -1), ticks = parseInt(q.get("ticks"), 1);
            Window w = windowAt(px, py);
            if (w == null) return "no window at this point";
            Point o = w.getLocationOnScreen();
            int x = px - o.x, y = py - o.y;
            for (int i = 0; i < Math.abs(ticks); i++) {
                post(new MouseWheelEvent(w, MouseEvent.MOUSE_WHEEL, System.currentTimeMillis(), 0, x, y, 0, false,
                        MouseWheelEvent.WHEEL_UNIT_SCROLL, 3, Integer.signum(ticks)));
            }
            return "";
        });
    }

    /**
     * Scroll to a cell of the table with this number, to a row of the tree at this point, or to the control with just this
     * place. What is out of view has a place on the screen too, outside its pane.
     */
    private static void handleShow(HttpExchange ex) throws IOException {
        act(ex, q -> {
            Rectangle r = new Rectangle(parseInt(q.get("x"), -1), parseInt(q.get("y"), -1), parseInt(q.get("width"), 1), parseInt(q.get("height"), 1));
            int table = parseInt(q.get("table"), 0);
            List<Component> all = table != 0 ? showing(keyWindow(), c -> c instanceof JTable && System.identityHashCode(c) == table)
                    : "1".equals(q.get("tree")) ? treesAt(keyWindow(), r.x, r.y + r.height / 2)
                    : showing(keyWindow(), c -> c instanceof JComponent && r.equals(screenBounds(c)));
            if (all.isEmpty()) return "nothing to scroll at this point";
            Component at = all.get(0);
            Point o = at.getLocationOnScreen();
            Rectangle me = table != 0 ? ((JTable) at).getCellRect(parseInt(q.get("row"), 0), parseInt(q.get("col"), 0), false)
                    : new Rectangle(r.x - o.x, r.y - o.y, r.width, r.height);
            // first with its neighbours, then just the middle in case the pane is too small for them
            Rectangle wide = new Rectangle(me.x, me.y - 40, me.width, me.height + 80), mid = new Rectangle(me.x + me.width / 2 - 8, me.y + me.height / 2 - 8, 16, 16);
            for (Rectangle part : new Rectangle[] {wide, mid}) {
                // one pane may be in another, and Swing scrolls only the inner one
                for (Component c = at.getParent(); c != null; c = c.getParent()) {
                    if (c instanceof JViewport) ((JViewport) c).scrollRectToVisible(SwingUtilities.convertRectangle(at, part, c));
                }
            }
            return "";
        });
    }

    /** Open every group of the tree at this point, if there is one. */
    private static void handleUnfold(HttpExchange ex) throws IOException {
        act(ex, q -> {
            for (Component at : treesAt(keyWindow(), parseInt(q.get("x"), -1), parseInt(q.get("y"), -1))) {
                JTree tree = (JTree) at;
                for (int i = 0; i < tree.getRowCount() && i < MAX_TREE_ROWS; i++) {
                    if (tree.isCollapsed(i)) tree.expandRow(i);
                }
            }
            return "";
        });
    }

    /**
     * Before it shows the list of chips CubeMX downloads its catalogue, and it reads all chips and boards again even when
     * that is declined: 8 seconds for each new project. With on=0 it holds the catalogue for fresh, until on=1.
     * A CubeMX without these classes goes on as it is.
     */
    private static void handleRefresh(HttpExchange ex) throws IOException {
        act(ex, q -> {
            boolean on = "1".equals(q.get("on"));
            for (String name : new String[] {"DbMcus", "DbBoards", "DbExamples"}) {
                try {
                    Class<?> c = Class.forName("com.st.microxplorer.mcufinder.db." + name, true, ClassLoader.getSystemClassLoader());
                    Object db = c.getMethod("getDbManager").invoke(null);
                    int now = (Integer) c.getMethod("getAutoRefreshStatus").invoke(db);
                    if (now == (on ? HELD : 0)) c.getMethod("setAutoRefreshStatus", int.class).invoke(db, on ? 0 : HELD);
                } catch (ReflectiveOperationException | LinkageError e) {
                    return "";
                }
            }
            return "";
        });
    }

    /** Our own mark; CubeMX itself writes 1 or 3 after a download, and asks only for 0. */
    private static final int HELD = 9;

    /**
     * The trees that this point belongs to, whether that part of them is in view or not. A long one reaches under what
     * comes after it, so those with a part in view go first. Only rows of the Mode pane are asked for, and that is one tree.
     */
    private static List<Component> treesAt(Component c, int px, int py) {
        List<Component> all = showing(c, x -> x instanceof JTree && screenBounds(x) != null && screenBounds(x).contains(px, py));
        List<Component> seen = new ArrayList<>(all);
        seen.removeIf(x -> ((JComponent) x).getVisibleRect().isEmpty());
        return seen.isEmpty() ? all : seen;
    }

    private static List<Component> showing(Component c, java.util.function.Predicate<Component> is) {
        List<Component> to = new ArrayList<>();
        if (c == null || !c.isShowing()) return to;
        if (is.test(c)) to.add(c);
        if (c instanceof Container) {
            for (Component in : ((Container) c).getComponents()) to.addAll(showing(in, is));
        }
        return to;
    }

    private static void handleType(HttpExchange ex) throws IOException {
        act(ex, true, q -> {
            for (char ch : q.getOrDefault("text", "").toCharArray()) {
                int code = KeyEvent.getExtendedKeyCodeForChar(ch);
                key(KeyEvent.KEY_PRESSED, 0, code, ch);
                key(KeyEvent.KEY_TYPED, 0, KeyEvent.VK_UNDEFINED, ch);
                key(KeyEvent.KEY_RELEASED, 0, code, ch);
            }
            return "";
        });
    }

    /** Replace the whole text of the focused text field in one edit, without touching the system clipboard. */
    private static void handlePaste(HttpExchange ex) throws IOException {
        act(ex, true, q -> {
            Component c = keyTarget();
            if (!(c instanceof JTextComponent)) return "no text field has focus";
            JTextComponent tc = (JTextComponent) c;
            tc.selectAll();
            tc.replaceSelection(q.getOrDefault("text", ""));
            return "";
        });
    }

    /** One key with its helpers held, such as ctrl+l. */
    private static void handleKeys(HttpExchange ex) throws IOException {
        act(ex, true, q -> {
            int mods = 0;
            for (String k : q.getOrDefault("combo", "").toLowerCase(java.util.Locale.ROOT).split("\\+")) {
                int code;
                char ch = KeyEvent.CHAR_UNDEFINED;
                switch (k) {
                    case "ctrl": mods |= InputEvent.CTRL_DOWN_MASK; continue;
                    case "alt": mods |= InputEvent.ALT_DOWN_MASK; continue;
                    case "shift": mods |= InputEvent.SHIFT_DOWN_MASK; continue;
                    case "enter": code = KeyEvent.VK_ENTER; ch = '\n'; break;
                    case "esc": code = KeyEvent.VK_ESCAPE; ch = 27; break;
                    case "tab": code = KeyEvent.VK_TAB; ch = '\t'; break;
                    case "space": code = KeyEvent.VK_SPACE; ch = ' '; break;
                    case "backspace": code = KeyEvent.VK_BACK_SPACE; ch = '\b'; break;
                    case "delete": code = KeyEvent.VK_DELETE; ch = 127; break;
                    case "up": code = KeyEvent.VK_UP; break;
                    case "down": code = KeyEvent.VK_DOWN; break;
                    case "left": code = KeyEvent.VK_LEFT; break;
                    case "right": code = KeyEvent.VK_RIGHT; break;
                    case "home": code = KeyEvent.VK_HOME; break;
                    case "end": code = KeyEvent.VK_END; break;
                    case "pageup": code = KeyEvent.VK_PAGE_UP; break;
                    case "pagedown": code = KeyEvent.VK_PAGE_DOWN; break;
                    default:
                        if (k.matches("f([1-9]|1[0-2])")) {
                            code = KeyEvent.VK_F1 + Integer.parseInt(k.substring(1)) - 1;
                        } else if (k.length() == 1) {
                            ch = k.charAt(0);
                            code = KeyEvent.getExtendedKeyCodeForChar(ch);
                        } else {
                            return "unknown key " + k;
                        }
                }
                if (ch == 'a' && mods == InputEvent.CTRL_DOWN_MASK && keyTarget() instanceof JTextComponent) {
                    ((JTextComponent) keyTarget()).selectAll(); // on macOS these keys mean something else in a field
                    return "";
                }
                key(KeyEvent.KEY_PRESSED, mods, code, ch);
                if (ch != KeyEvent.CHAR_UNDEFINED && (mods & (InputEvent.CTRL_DOWN_MASK | InputEvent.ALT_DOWN_MASK)) == 0) {
                    key(KeyEvent.KEY_TYPED, mods, KeyEvent.VK_UNDEFINED, ch);
                }
                key(KeyEvent.KEY_RELEASED, mods, code, ch);
            }
            return "";
        });
    }

    // ---- The sign: a red frame, the step at work and a pointer, drawn by the window itself, so it moves with it. ----

    private static volatile String signText = "";
    private static volatile boolean signAsks = false;
    private static volatile boolean signHidden = false;
    private static volatile long signUntilNs = System.nanoTime();
    private static volatile Window clickedWindow;
    private static volatile Point clickedAt;
    private static javax.swing.Timer signTimer;

    private static final class Sign extends JComponent {
        @Override
        public boolean contains(int x, int y) {
            return false; // the mouse goes through it
        }

        @Override
        protected void paintComponent(java.awt.Graphics g0) {
            if (signHidden || signText.isEmpty()) return;
            Graphics2D g = (Graphics2D) g0.create();
            g.setRenderingHint(java.awt.RenderingHints.KEY_ANTIALIASING, java.awt.RenderingHints.VALUE_ANTIALIAS_ON);
            g.setRenderingHint(java.awt.RenderingHints.KEY_TEXT_ANTIALIASING, java.awt.RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
            java.awt.Color colour = signAsks ? new java.awt.Color(214, 128, 0) : new java.awt.Color(220, 30, 40);
            int w = getWidth(), h = getHeight();
            g.setColor(colour);
            g.setStroke(new java.awt.BasicStroke(5));
            g.drawRect(2, 2, w - 5, h - 5);
            Window mine = SwingUtilities.getWindowAncestor(this);
            if (mine instanceof Frame) {
                g.setFont(new java.awt.Font(java.awt.Font.SANS_SERIF, java.awt.Font.BOLD, 14));
                java.awt.FontMetrics fm = g.getFontMetrics();
                String text = signText;
                while (text.length() > 20 && fm.stringWidth(text) > w - 80) text = text.substring(0, text.length() - 4) + "...";
                int tw = fm.stringWidth(text) + 32, x = (w - tw) / 2, y = h - 46;
                g.fillRoundRect(x, y, tw, 30, 30, 30);
                g.setColor(java.awt.Color.WHITE);
                g.drawString(text, x + 16, y + 20);
            }
            Point p = clickedAt;
            if (p != null && mine == clickedWindow) {
                Point o = SwingUtilities.convertPoint(mine, p, this);
                int[] xs = {0, 0, 5, 8, 11, 8, 14}, ys = {0, 19, 15, 22, 21, 14, 14};
                java.awt.Polygon arrow = new java.awt.Polygon(xs, ys, xs.length);
                arrow.translate(o.x, o.y);
                g.setColor(colour);
                g.fillPolygon(arrow);
                g.setColor(java.awt.Color.WHITE);
                g.setStroke(new java.awt.BasicStroke(1.5f));
                g.drawPolygon(arrow);
            }
            g.dispose();
        }
    }

    /** Puts the sign on every open window, also on dialogs that open later, and takes it away when no one is at work. */
    private static void tendSigns() {
        if (System.nanoTime() > signUntilNs) signText = "";
        boolean last = !atWork(); // asked before the windows: time may run out in between
        for (Window w : Window.getWindows()) {
            tendFocus(w); // one that is hidden may be shown again
            if (!(w instanceof javax.swing.RootPaneContainer) || isPopupWindow(w) || !w.isShowing()) continue;
            javax.swing.JLayeredPane pane = ((javax.swing.RootPaneContainer) w).getLayeredPane();
            Sign sign = null;
            for (Component c : pane.getComponents()) {
                if (c instanceof Sign) sign = (Sign) c;
            }
            if (signText.isEmpty()) {
                if (sign != null) {
                    pane.remove(sign);
                    pane.repaint();
                }
                continue;
            }
            if (sign == null) {
                sign = new Sign();
                pane.add(sign, Integer.valueOf(500)); // over menus and open lists
            }
            if (sign.getWidth() != pane.getWidth() || sign.getHeight() != pane.getHeight()) {
                sign.setBounds(0, 0, pane.getWidth(), pane.getHeight());
            }
            sign.repaint();
        }
        if (last) {
            stopPretending(true);
            signTimer.stop();
        }
    }

    /** At once, before the next click opens a window, and then until no one is at work. */
    private static void startTending() {
        if (signTimer == null) signTimer = new javax.swing.Timer(150, e -> tendSigns());
        signTimer.start();
        tendSigns();
    }

    private static void handleSign(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        Map<String, String> q = parseQuery(ex.getRequestURI().getRawQuery());
        signAsks = "1".equals(q.get("asks"));
        signUntilNs = System.nanoTime() + parseInt(q.get("seconds"), 10) * 1_000_000_000L; // before the text: the timer takes an old one away
        signText = q.getOrDefault("text", "");
        if (signText.isEmpty()) startedNs = System.nanoTime(); // the AI is done, also with a CubeMX that has just come up
        SwingUtilities.invokeLater(MxHelper::startTending);
        sendJson(ex, 200, "{\"ok\":true}");
    }

    /** A picture of a window, painted by Java: also right when other windows cover it. */
    private static void handleShot(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        Map<String, String> q = parseQuery(ex.getRequestURI().getRawQuery());
        AtomicReference<BufferedImage> res = new AtomicReference<>();
        try {
            SwingUtilities.invokeAndWait(() -> {
                Window w = keyWindow();
                Rectangle b = w == null ? null : screenBounds(w);
                if (b == null || b.width <= 0 || b.height <= 0) return;
                int cx = Math.max(0, parseInt(q.get("x"), 0));
                int cy = Math.max(0, parseInt(q.get("y"), 0));
                if (cx >= b.width || cy >= b.height) return;
                int cw = parseInt(q.get("w"), b.width - cx);
                int ch = parseInt(q.get("h"), b.height - cy);
                cw = Math.max(1, Math.min(cw, b.width - cx));
                ch = Math.max(1, Math.min(ch, b.height - cy));
                BufferedImage img = new BufferedImage(cw, ch, BufferedImage.TYPE_INT_RGB);
                signHidden = true;
                try {
                    for (Window v : Window.getWindows()) {
                        Rectangle vb = v != null && v.isShowing() && (v == w || isPopupWindow(v)) ? screenBounds(v) : null;
                        if (vb == null) continue;
                        if (vb.x + vb.width <= b.x + cx || vb.x >= b.x + cx + cw || vb.y + vb.height <= b.y + cy || vb.y >= b.y + cy + ch) continue;
                        Graphics2D g = img.createGraphics();
                        g.translate(vb.x - b.x - cx, vb.y - b.y - cy);
                        g.clipRect(b.x + cx - vb.x, b.y + cy - vb.y, cw, ch);
                        v.paint(g);
                        g.dispose();
                    }
                } finally {
                    signHidden = false;
                }
                res.set(img);
            });
            BufferedImage img = res.get();
            if (img == null) {
                sendJson(ex, 500, "{\"ok\":false,\"error\":\"no window\"}");
                return;
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            if ("1".equals(q.get("raw"))) { // width, height, then red, green and blue of every point
                int iw = img.getWidth(), ih = img.getHeight();
                int[] px = ((java.awt.image.DataBufferInt) img.getRaster().getDataBuffer()).getData();
                byte[] raw = new byte[8 + px.length * 3];
                raw[0] = (byte) (iw >> 24); raw[1] = (byte) (iw >> 16); raw[2] = (byte) (iw >> 8); raw[3] = (byte) iw;
                raw[4] = (byte) (ih >> 24); raw[5] = (byte) (ih >> 16); raw[6] = (byte) (ih >> 8); raw[7] = (byte) ih;
                int k = 8;
                for (int p : px) {
                    raw[k++] = (byte) (p >> 16);
                    raw[k++] = (byte) (p >> 8);
                    raw[k++] = (byte) p;
                }
                out.write(raw);
            } else {
                ImageIO.write(img, "png", out);
            }
            ex.getResponseHeaders().set("Content-Type", "application/octet-stream");
            ex.sendResponseHeaders(200, out.size());
            try (OutputStream os = ex.getResponseBody()) {
                out.writeTo(os);
            }
        } catch (Throwable t) {
            sendJson(ex, 500, "{\"ok\":false,\"error\":" + js(String.valueOf(t)) + "}");
        }
    }

    /** Make the main window large, without bringing it to the front. */
    private static void handleWindow(HttpExchange ex) throws IOException {
        act(ex, q -> {
            for (Window w : Window.getWindows()) {
                if (!(w instanceof Frame) || !w.isShowing() || !windowTitle(w).startsWith("STM32CubeMX")) continue;
                Frame f = (Frame) w;
                if ((f.getExtendedState() & Frame.ICONIFIED) != 0) f.setExtendedState(f.getExtendedState() & ~Frame.ICONIFIED);
                Rectangle all = java.awt.GraphicsEnvironment.getLocalGraphicsEnvironment().getMaximumWindowBounds();
                if ("1".equals(q.get("large")) && f.getExtendedState() == Frame.NORMAL) f.setBounds(all);
            }
            return "";
        });
    }

    /** End a CubeMX that hangs. The caller has asked the user, or it is a project the plan itself made. */
    private static void handleExit(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        sendJson(ex, 200, "{\"ok\":true}");
        Runtime.getRuntime().halt(0);
    }

    /** True when everything that waits for the window is worked off in time. */
    private static boolean drained(int seconds) throws InterruptedException {
        java.util.concurrent.CountDownLatch done = new java.util.concurrent.CountDownLatch(1);
        SwingUtilities.invokeLater(done::countDown);
        return done.await(seconds, java.util.concurrent.TimeUnit.SECONDS);
    }

    /** CubeMX works on in SwingWorker threads after a click, such as for the clock tree. The next action must wait. */
    private static boolean working() {
        try {
            Class<?> c = Class.forName("sun.awt.AppContext");
            Object ctx = c.getMethod("getAppContext").invoke(null);
            if (ctx == null) return false;
            java.lang.reflect.Method get = c.getMethod("get", Object.class);
            Object pool = get.invoke(ctx, javax.swing.SwingWorker.class);
            if (pool instanceof java.util.concurrent.ThreadPoolExecutor) {
                java.util.concurrent.ThreadPoolExecutor exec = (java.util.concurrent.ThreadPoolExecutor) pool;
                if (exec.getActiveCount() > 0 || !exec.getQueue().isEmpty()) return true;
            }
            // SwingWorker.done() is batched onto a 33 ms Timer in AccumulativeRunnable; wait until it has flushed too.
            java.lang.reflect.Field keyField = javax.swing.SwingWorker.class.getDeclaredField("DO_SUBMIT_KEY");
            keyField.setAccessible(true);
            Object submit = get.invoke(ctx, keyField.get(null));
            if (submit != null) {
                java.lang.reflect.Field argsField = submit.getClass().getSuperclass().getDeclaredField("arguments");
                argsField.setAccessible(true);
                synchronized (submit) {
                    if (argsField.get(submit) != null) return true;
                }
            }
        } catch (Throwable ignored) {
        }
        return false;
    }

    private static Set<Window> showingDialogs() {
        Set<Window> out = Collections.newSetFromMap(new IdentityHashMap<>());
        for (Window w : Window.getWindows()) {
            if (w instanceof Dialog && w.isShowing()) out.add(w);
        }
        return out;
    }

    private static boolean hasNewDialog(Set<Window> before) {
        for (Window w : Window.getWindows()) {
            if (w instanceof Dialog && w.isShowing() && !before.contains(w)) return true;
        }
        return false;
    }

    private interface Action {
        String run(Map<String, String> q) throws Exception;
    }

    /** Run an action in the thread of the window, and answer when CubeMX has worked it off. */
    private static void act(HttpExchange ex, Action action) throws IOException {
        act(ex, false, action);
    }

    private static void act(HttpExchange ex, boolean mayBlock, Action action) throws IOException {
        if (!checkAuth(ex)) return;
        Map<String, String> q = parseQuery(ex.getRequestURI().getRawQuery());
        AtomicReference<String> err = new AtomicReference<>();
        AtomicBoolean taken = new AtomicBoolean(); // by the window, or by us when it does not come to it
        java.util.concurrent.CountDownLatch begun = new java.util.concurrent.CountDownLatch(1);
        Set<Window> dialogsBefore = showingDialogs();
        try {
            SwingUtilities.invokeLater(() -> {
                if (!taken.compareAndSet(false, true)) return; // too late: the caller was told that nothing happened
                boolean user = System.nanoTime() - userNs < 2_000_000_000L; // they work in this window: they go first
                if (user) err.set("user");
                if (mayBlock) begun.countDown(); // a key that opens a dialog comes back only when the dialog is closed
                if (user) {
                    if (!mayBlock) begun.countDown();
                    return;
                }
                try {
                    OURS.clear(); // moves that Java has merged never come out of the queue
                    keepPopupNs = System.nanoTime() + 10_000_000_000L;
                    err.set(action.run(q));
                } catch (Throwable t) {
                    err.set(String.valueOf(t));
                } finally {
                    if (!mayBlock) begun.countDown();
                }
            });
            if (!begun.await(20, java.util.concurrent.TimeUnit.SECONDS) && taken.compareAndSet(false, true)) {
                sendJson(ex, 200, "{\"ok\":false,\"error\":\"CubeMX is busy\"}");
                return;
            }
            // a click can start long work or open a dialog: then the caller looks for itself
            if (drained(3)) drained(3);
            if (working() && !hasNewDialog(dialogsBefore)) {
                long limit = System.nanoTime() + 2_500_000_000L; // cap for work that runs for many seconds (e.g. loading a chip)
                while (System.nanoTime() < limit && !hasNewDialog(dialogsBefore)) {
                    while (working() && System.nanoTime() < limit && !hasNewDialog(dialogsBefore)) {
                        Thread.sleep(10);
                    }
                    if (hasNewDialog(dialogsBefore) || !drained(3)) break;
                    if (!working()) break;
                }
            }
            String why = err.get() == null ? "" : err.get();
            sendJson(ex, 200, "{\"ok\":" + why.isEmpty() + ",\"error\":" + js(why) + "}");
        } catch (Throwable t) {
            sendJson(ex, 500, "{\"ok\":false,\"error\":" + js(String.valueOf(t)) + "}");
        }
    }

    private static void handleSnapshot(HttpExchange ex) throws IOException {
        if (!checkAuth(ex)) return;
        long t0 = System.nanoTime();
        Map<String, String> q = parseQuery(ex.getRequestURI().getRawQuery());
        final int sx = parseInt(q.get("scope_x"), 0);
        final int sy = parseInt(q.get("scope_y"), 0);
        final int sw = parseInt(q.get("scope_w"), 0);
        final int sh = parseInt(q.get("scope_h"), 0);
        final Rectangle scopeRect = (sw > 0 && sh > 0) ? new Rectangle(sx, sy, sw, sh) : null;
        final String targetTitle = q.getOrDefault("window_title", "");
        final boolean windowsOnly = "1".equals(q.get("windows_only"));
        final String probe = q.getOrDefault("probe", "");
        final boolean includeTables = !windowsOnly && !"0".equals(q.getOrDefault("include_tables", "1"));
        final boolean interactiveOnly = "1".equals(q.getOrDefault("interactive_only", "0"));
        final int maxElements = Math.max(50, Math.min(2000, parseInt(q.get("max_elements"), MAX_ELEMENTS_DEFAULT)));
        final int maxTableRows = Math.max(10, Math.min(200, parseInt(q.get("max_table_rows"), MAX_TABLE_ROWS_DEFAULT)));

        AtomicReference<String> res = new AtomicReference<>("{}");
        try {
            Runnable task = () -> {
                long edt0 = System.nanoTime();
                res.set(buildSnapshotJson(scopeRect, targetTitle, includeTables, interactiveOnly, windowsOnly, probe, maxElements, maxTableRows, t0, edt0));
            };
            if (SwingUtilities.isEventDispatchThread()) {
                task.run();
            } else {
                SwingUtilities.invokeAndWait(task);
            }
            sendJson(ex, 200, res.get());
        } catch (Throwable t) {
            sendJson(ex, 500, "{\"ok\":false,\"error\":" + js(String.valueOf(t)) + "}");
        }
    }

    private static Component findShowingNamed(Component c, String name, int depth) {
        if (c == null || !c.isShowing() || depth > 40 || c.getWidth() <= 0 || c.getHeight() <= 0) return null;
        if (name.equals(c.getName())) return c;
        if (c instanceof Container) {
            for (Component ch : ((Container) c).getComponents()) {
                Component found = findShowingNamed(ch, name, depth + 1);
                if (found != null) return found;
            }
        }
        return null;
    }

    private static String buildSnapshotJson(
            Rectangle scopeRect,
            String targetTitle,
            boolean includeTables,
            boolean interactiveOnly,
            boolean windowsOnly,
            String probe,
            int maxElements,
            int maxTableRows,
            long reqStartNs,
            long edtStartNs
    ) {
        Window[] allWindows = Window.getWindows();
        List<Window> showingWindows = new ArrayList<>();
        for (Window w : allWindows) {
            if (w != null && w.isShowing() && w.getWidth() > 0 && w.getHeight() > 0) {
                showingWindows.add(w);
            }
        }

        // Determine primary target window(s) to traverse:
        // Always include open popup/menu windows on top of the active/target window.
        Window primaryWin = null;
        if (targetTitle != null && !targetTitle.isEmpty()) {
            for (Window w : showingWindows) {
                String wt = windowTitle(w);
                if (wt.equals(targetTitle)) {
                    primaryWin = w;
                    break;
                }
            }
        }
        if (primaryWin == null) {
            // Prefer active dialog, then active frame, then last showing dialog, then largest frame.
            for (Window w : showingWindows) {
                if (w.isActive() && (w instanceof Dialog)) {
                    primaryWin = w;
                    break;
                }
            }
            if (primaryWin == null) {
                for (int i = showingWindows.size() - 1; i >= 0; i--) {
                    Window w = showingWindows.get(i);
                    if (w instanceof Dialog) {
                        primaryWin = w;
                        break;
                    }
                }
            }
            if (primaryWin == null) {
                for (Window w : showingWindows) {
                    if (w.isActive() && (w instanceof Frame)) {
                        primaryWin = w;
                        break;
                    }
                }
            }
            if (primaryWin == null) {
                long bestArea = -1;
                for (Window w : showingWindows) {
                    if (w instanceof Frame) {
                        long a = (long) w.getWidth() * w.getHeight();
                        if (a > bestArea) {
                            bestArea = a;
                            primaryWin = w;
                        }
                    }
                }
            }
            if (primaryWin == null && !showingWindows.isEmpty()) {
                primaryWin = showingWindows.get(showingWindows.size() - 1);
            }
        }

        List<Window> walkRoots = new ArrayList<>();
        // Walk visible popups (combo lists, context menus) FIRST so they are never truncated.
        for (Window w : showingWindows) {
            if (isPopupWindow(w) && w != primaryWin) {
                walkRoots.add(w);
            }
        }
        if (primaryWin != null) {
            walkRoots.add(primaryWin);
        }

        StringBuilder elementsBuf = new StringBuilder(windowsOnly ? 128 : 16384);
        StringBuilder tablesBuf = new StringBuilder(windowsOnly ? 16 : 4096);
        int[] counts = new int[]{0, 0}; // [elemCount, tableCount]
        boolean[] truncated = new boolean[]{false};

        if (windowsOnly) {
            Window probeWin = primaryWin;
            if ((targetTitle == null || targetTitle.isEmpty()) && !(probeWin instanceof Frame)) {
                long bestArea = -1;
                for (Window w : showingWindows) {
                    if (w instanceof Frame) {
                        long a = (long) w.getWidth() * w.getHeight();
                        if (a > bestArea) {
                            bestArea = a;
                            probeWin = w;
                        }
                    }
                }
            }
            Component found = (probe != null && !probe.isEmpty() && probeWin != null) ? findShowingNamed(probeWin, probe, 0) : null;
            if (found != null) {
                elementsBuf.append("{\"role\":\"probe\",\"name\":").append(js(probe))
                           .append(",\"value\":").append(js(Integer.toHexString(System.identityHashCode(found))))
                           .append(",\"rect\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1}}");
                counts[0] = 1;
            }
        } else {
            Set<Object> visited = Collections.newSetFromMap(new HashMap<>());

            // Also capture any active Swing popup menu from MenuSelectionManager (lightweight popups!).
            try {
                MenuElement[] selPath = MenuSelectionManager.defaultManager().getSelectedPath();
                if (selPath != null) {
                    for (MenuElement me : selPath) {
                        Component comp = me.getComponent();
                        if (comp instanceof JPopupMenu && comp.isShowing()) {
                            walkComponent(
                                    comp, scopeRect, includeTables, interactiveOnly,
                                    maxElements, maxTableRows, elementsBuf, tablesBuf, counts, truncated, visited, 0
                            );
                        }
                    }
                }
            } catch (Throwable ignored) {
            }

            for (Window root : walkRoots) {
                if (counts[0] >= maxElements) {
                    truncated[0] = true;
                    break;
                }
                // Do not apply scopeRect clip to floating popup windows (dropdown lists / context menus).
                Rectangle effScope = isPopupWindow(root) ? null : scopeRect;
                walkComponent(
                        root, effScope, includeTables, interactiveOnly,
                        maxElements, maxTableRows, elementsBuf, tablesBuf, counts, truncated, visited, 0
                );
            }
        }

        long nowNs = System.nanoTime();
        double edtMs = (nowNs - edtStartNs) / 1_000_000.0;
        double totalMs = (nowNs - reqStartNs) / 1_000_000.0;

        StringBuilder sb = new StringBuilder(elementsBuf.length() + tablesBuf.length() + 1024);
        sb.append("{\"ok\":true,\"observer\":\"swing_java_agent\",\"edt_ms\":").append(fmtNum(edtMs))
          .append(",\"total_ms\":").append(fmtNum(totalMs))
          .append(",\"truncated\":").append(truncated[0])
          .append(",\"truncation_reason\":").append(js(truncated[0] ? "max_elements" : ""))
          .append(",\"windows\":[");

        for (int i = 0; i < showingWindows.size(); i++) {
            if (i > 0) sb.append(',');
            Window w = showingWindows.get(i);
            Rectangle wr = screenBounds(w);
            sb.append("{\"title\":").append(js(windowTitle(w)))
              .append(",\"class_name\":").append(js(w.getClass().getSimpleName()))
              .append(",\"is_dialog\":").append(w instanceof Dialog)
              .append(",\"is_popup\":").append(isPopupWindow(w))
              .append(",\"is_modal\":").append((w instanceof Dialog) && ((Dialog) w).isModal())
              .append(",\"is_active\":").append(w.isActive())
              .append(",\"is_focused\":").append(w.isFocused());
            if (wr != null) {
                sb.append(",\"rect\":{\"x\":").append(wr.x)
                  .append(",\"y\":").append(wr.y)
                  .append(",\"width\":").append(wr.width)
                  .append(",\"height\":").append(wr.height).append('}');
            } else {
                sb.append(",\"rect\":{\"x\":0,\"y\":0,\"width\":0,\"height\":0}");
            }
            sb.append('}');
        }

        sb.append("],\"element_count\":").append(counts[0])
          .append(",\"elements\":[").append(elementsBuf).append(']')
          .append(",\"tables\":[").append(tablesBuf).append(']');
        if (includeTables) {
            StringBuilder rows = new StringBuilder(16384);
            treeRows(primaryWin, rows, new int[]{0, 0});
            sb.append(",\"rows\":[").append(rows).append(']');
        }
        return sb.append('}').toString();
    }

    /** Every row of the trees in a window, also those out of view. */
    private static void treeRows(Component c, StringBuilder out, int[] counts) {
        if (c == null || !c.isShowing()) return;
        if (c instanceof JTree) {
            emitTreeElements((JTree) c, null, true, false, 2000, out, counts, new boolean[1]);
        } else if (c instanceof Container) {
            for (Component in : ((Container) c).getComponents()) treeRows(in, out, counts);
        }
    }

    private static void walkComponent(
            Component comp,
            Rectangle scopeRect,
            boolean includeTables,
            boolean interactiveOnly,
            int maxElements,
            int maxTableRows,
            StringBuilder elementsBuf,
            StringBuilder tablesBuf,
            int[] counts,
            boolean[] truncated,
            Set<Object> visited,
            int depth
    ) {
        if (comp == null || !comp.isShowing() || visited.contains(comp) || depth > 40) {
            return;
        }
        if (counts[0] >= maxElements) {
            truncated[0] = true;
            return;
        }
        visited.add(comp);

        Rectangle bounds = screenBounds(comp);
        if (bounds == null || bounds.width <= 0 || bounds.height <= 0) {
            return;
        }
        if (scopeRect != null && !(comp instanceof Window) && !bounds.intersects(scopeRect)) {
            return;
        }

        // 1. JTabbedPane: emit every tab header with exact tab bounds, then descend ONLY into selected tab!
        if (comp instanceof JTabbedPane) {
            JTabbedPane tp = (JTabbedPane) comp;
            int tabCount = tp.getTabCount();
            int selIdx = tp.getSelectedIndex();
            Point origin = tp.getLocationOnScreen();
            for (int i = 0; i < tabCount && counts[0] < maxElements; i++) {
                try {
                    Rectangle tr = tp.getBoundsAt(i);
                    if (tr == null || tr.width <= 0 || tr.height <= 0) continue;
                    Rectangle physTr = new Rectangle(
                            origin.x + tr.x,
                            origin.y + tr.y,
                            tr.width,
                            tr.height
                    );
                    if (scopeRect != null && !physTr.intersects(scopeRect)) continue;
                    String tabTitle = cleanText(tp.getTitleAt(i));
                    if (tabTitle.isEmpty()) {
                        Component tabComp = tp.getTabComponentAt(i);
                        if (tabComp != null) tabTitle = extractTextRecursive(tabComp);
                    }
                    String tip = cleanText(tp.getToolTipTextAt(i));
                    List<String> states = new ArrayList<>();
                    if (tp.isEnabledAt(i)) states.add("enabled");
                    if (i == selIdx) states.add("selected");
                    emitElement(elementsBuf, counts, "page tab", tabTitle, "", tip,
                            physTr, states, "unknown", -1, -1, "", "", null, i, false);
                } catch (Throwable ignored) {
                }
            }
            // Descend ONLY into the currently selected tab component (skips all hidden inactive tabs!).
            Component selComp = tp.getSelectedComponent();
            if (selComp != null && selComp.isShowing()) {
                walkComponent(selComp, scopeRect, includeTables, interactiveOnly,
                        maxElements, maxTableRows, elementsBuf, tablesBuf, counts, truncated, visited, depth + 1);
            }
            return;
        }

        // 2. JTable: extract full table model + rendered cells with exact getCellRect bounds!
        if (comp instanceof JTable) {
            JTable table = (JTable) comp;
            if (includeTables) {
                if (counts[1] > 0) tablesBuf.append(',');
                appendTableJson(tablesBuf, table, maxTableRows, scopeRect);
                counts[1]++;
            }
            emitTableElements(table, scopeRect, interactiveOnly, maxElements, maxTableRows, elementsBuf, counts, truncated);
            return;
        }

        // 3. JTree: extract every visible row with exact getRowBounds + rendered sub-controls!
        if (comp instanceof JTree) {
            JTree tree = (JTree) comp;
            emitTreeElements(tree, scopeRect, false, interactiveOnly, maxElements, elementsBuf, counts, truncated);
            return;
        }

        // 4. JComboBox: emit with ALL items even when closed!
        if (comp instanceof JComboBox) {
            JComboBox<?> combo = (JComboBox<?>) comp;
            emitComboElement(combo, bounds, elementsBuf, counts);
            return;
        }

        // 5. JList (e.g. open combo dropdown or selection list): emit visible rows with exact cell bounds!
        if (comp instanceof JList) {
            JList<?> list = (JList<?>) comp;
            emitListElements(list, bounds, scopeRect, maxElements, elementsBuf, counts, truncated);
            return;
        }

        // 6. Standard atomic Swing widgets
        if (comp instanceof AbstractButton) {
            AbstractButton btn = (AbstractButton) comp;
            String role = (btn instanceof JCheckBox) ? "check box"
                    : (btn instanceof JRadioButton) ? "radio button"
                    : (btn instanceof JToggleButton) ? "toggle button"
                    : (btn instanceof JMenu) ? "menu"
                    : (btn instanceof JMenuItem) ? "menu item"
                    : "push button";
            String name = cleanText(btn.getText());
            String tip = cleanText(btn.getToolTipText());
            if (name.isEmpty()) name = cleanText(btn.getAccessibleContext() != null ? btn.getAccessibleContext().getAccessibleName() : "");
            if (name.isEmpty()) name = tip;
            List<String> states = basicStates(btn);
            String checked = "unknown";
            if (btn instanceof JCheckBox || btn instanceof JRadioButton || btn instanceof JToggleButton) {
                boolean sel = btn.isSelected();
                checked = sel ? "true" : "false";
                if (sel) states.add("checked");
            }
            if (!name.isEmpty() || !tip.isEmpty() || !interactiveOnly) {
                emitElement(elementsBuf, counts, role, name, "", tip,
                        bounds, states, checked, -1, -1, "", "", null, -1, false);
            }
            if (btn instanceof JMenu) {
                JPopupMenu pm = ((JMenu) btn).getPopupMenu();
                if (pm != null && pm.isShowing()) {
                    walkComponent(pm, null, includeTables, interactiveOnly,
                            maxElements, maxTableRows, elementsBuf, tablesBuf, counts, truncated, visited, depth + 1);
                }
            }
            return;
        }

        if (comp instanceof JTextComponent) {
            JTextComponent tc = (JTextComponent) comp;
            String val = safeText(tc.getText());
            String name = cleanText(tc.getName());
            String tip = cleanText(tc.getToolTipText());
            if (name.isEmpty() && tc.getAccessibleContext() != null) {
                name = cleanText(tc.getAccessibleContext().getAccessibleName());
            }
            if (tip.isEmpty() && tc.getAccessibleContext() != null) {
                tip = cleanText(tc.getAccessibleContext().getAccessibleDescription());
            }
            List<String> states = basicStates(tc);
            if (tc.isEditable()) states.add("editable");
            emitElement(elementsBuf, counts, "text", name, val, tip,
                    bounds, states, "unknown", -1, -1, "", "", null, -1, false);
            return;
        }

        if (comp instanceof JSpinner) {
            JSpinner sp = (JSpinner) comp;
            String val = sp.getValue() != null ? cleanText(String.valueOf(sp.getValue())) : "";
            String name = cleanText(sp.getName());
            String tip = cleanText(sp.getToolTipText());
            List<String> states = basicStates(sp);
            states.add("editable");
            emitElement(elementsBuf, counts, "spin box", name, val, tip,
                    bounds, states, "unknown", -1, -1, "", "", null, -1, false);
            return;
        }

        if (comp instanceof JSlider) {
            JSlider sl = (JSlider) comp;
            String val = String.valueOf(sl.getValue());
            String tip = cleanText(sl.getToolTipText());
            emitElement(elementsBuf, counts, "slider", cleanText(sl.getName()), val, tip,
                    bounds, basicStates(sl), "unknown", -1, -1, "", "", null, -1, false);
            return;
        }

        if (comp instanceof JProgressBar) {
            JProgressBar pb = (JProgressBar) comp;
            String val = pb.isIndeterminate() ? "indeterminate" : String.valueOf(pb.getValue());
            String txt = pb.isStringPainted() ? cleanText(pb.getString()) : "";
            emitElement(elementsBuf, counts, "progress bar", txt, val, cleanText(pb.getToolTipText()),
                    bounds, basicStates(pb), "unknown", -1, -1, "", "", null, -1, false);
            return;
        }

        if (comp instanceof JLabel) {
            if (!interactiveOnly) {
                JLabel lbl = (JLabel) comp;
                String txt = cleanText(lbl.getText());
                String tip = cleanText(lbl.getToolTipText());
                if (!txt.isEmpty() || !tip.isEmpty()) {
                    emitElement(elementsBuf, counts, "label", txt, "", tip,
                            bounds, basicStates(lbl), "unknown", -1, -1, "", "", null, -1, false);
                }
            }
            return;
        }

        // 7. Generic Container: recurse into visible children
        if (comp instanceof Container) {
            Container c = (Container) comp;
            Component[] children = c.getComponents();
            for (Component ch : children) {
                if (counts[0] >= maxElements) {
                    truncated[0] = true;
                    break;
                }
                if (ch != null && ch.isShowing()) {
                    walkComponent(ch, scopeRect, includeTables, interactiveOnly,
                            maxElements, maxTableRows, elementsBuf, tablesBuf, counts, truncated, visited, depth + 1);
                }
            }
        }
    }

    private static void emitComboElement(
            JComboBox<?> combo,
            Rectangle bounds,
            StringBuilder elementsBuf,
            int[] counts
    ) {
        Object sel = combo.getSelectedItem();
        String val = sel != null ? cleanText(String.valueOf(sel)) : "";
        String name = cleanText(combo.getName());
        String tip = cleanText(combo.getToolTipText());
        if (name.isEmpty() && combo.getAccessibleContext() != null) {
            name = cleanText(combo.getAccessibleContext().getAccessibleName());
        }
        List<String> states = basicStates(combo);
        if (combo.isEditable()) states.add("editable");
        if (combo.isPopupVisible()) states.add("expanded");
        int count = Math.min(combo.getItemCount(), MAX_COMBO_ITEMS);
        List<String> items = new ArrayList<>(count);
        for (int i = 0; i < count; i++) {
            try {
                Object it = combo.getItemAt(i);
                items.add(it != null ? cleanText(String.valueOf(it)) : "");
            } catch (Throwable ignored) {
            }
        }
        emitElement(elementsBuf, counts, "combo box", name, val, tip,
                bounds, states, "unknown", -1, -1, "", "", items, combo.getSelectedIndex(), false);
    }

    private static void emitListElements(
            JList<?> list,
            Rectangle listBounds,
            Rectangle scopeRect,
            int maxElements,
            StringBuilder elementsBuf,
            int[] counts,
            boolean[] truncated
    ) {
        ListModel<?> model = list.getModel();
        if (model == null) return;
        int size = model.getSize();
        int first = Math.max(0, list.getFirstVisibleIndex());
        int last = list.getLastVisibleIndex();
        if (last < first || last >= size) {
            first = 0;
            last = Math.min(size - 1, 60);
        }
        Point origin = list.getLocationOnScreen();
        Rectangle visRect = list.getVisibleRect();
        for (int i = first; i <= last && counts[0] < maxElements; i++) {
            try {
                Rectangle cr = list.getCellBounds(i, i);
                if (cr == null || cr.width <= 0 || cr.height <= 0) continue;
                if (visRect != null && !visRect.isEmpty() && !cr.intersects(visRect)) continue;
                Rectangle phys = new Rectangle(
                        origin.x + cr.x,
                        origin.y + cr.y,
                        cr.width,
                        cr.height
                );
                if (scopeRect != null && !phys.intersects(scopeRect)) continue;
                Object val = model.getElementAt(i);
                String text = val != null ? cleanText(String.valueOf(val)) : "";
                if (text.isEmpty() && list.getCellRenderer() != null) {
                    @SuppressWarnings({"rawtypes", "unchecked"})
                    javax.swing.ListCellRenderer lcr = list.getCellRenderer();
                    @SuppressWarnings("unchecked")
                    Component rc = lcr.getListCellRendererComponent(
                            list, val, i, list.isSelectedIndex(i), false);
                    if (rc != null) text = extractTextRecursive(rc);
                }
                List<String> states = new ArrayList<>();
                states.add("enabled");
                if (list.isSelectedIndex(i)) states.add("selected");
                emitElement(elementsBuf, counts, "list item", text, "", "",
                        phys, states, "unknown", i, 0, "", text, null, i, false);
            } catch (Throwable ignored) {
            }
        }
        if (last + 1 < size && counts[0] >= maxElements) {
            truncated[0] = true;
        }
    }

    private static void emitTreeElements(
            JTree tree,
            Rectangle scopeRect,
            boolean outOfViewToo,
            boolean interactiveOnly,
            int maxElements,
            StringBuilder elementsBuf,
            int[] counts,
            boolean[] truncated
    ) {
        int rowCount = Math.min(tree.getRowCount(), MAX_TREE_ROWS);
        if (rowCount <= 0) return;
        Rectangle visRect = tree.getVisibleRect();
        if (visRect == null || visRect.isEmpty() || visRect.width <= 1 || visRect.height <= 1) {
            return;
        }
        Point origin = tree.getLocationOnScreen();
        TreeCellRenderer renderer = tree.getCellRenderer();
        Map<TreePath, String> known = new HashMap<>();

        for (int row = 0; row < rowCount && counts[0] < maxElements; row++) {
            try {
                Rectangle rr = tree.getRowBounds(row);
                if (rr == null || rr.width <= 0 || rr.height <= 0) continue;
                if (!outOfViewToo && !visRect.contains(visRect.x, rr.y + rr.height / 2)) continue; // see emitTableElements
                Rectangle physRow = new Rectangle(
                        origin.x + rr.x,
                        origin.y + rr.y,
                        rr.width,
                        rr.height
                );
                if (scopeRect != null && !physRow.intersects(scopeRect)) continue;

                TreePath path = tree.getPathForRow(row);
                if (path == null) continue;
                Object node = path.getLastPathComponent();
                boolean selected = tree.isRowSelected(row);
                boolean expanded = tree.isExpanded(row);
                boolean leaf = tree.getModel().isLeaf(node);
                // before the row itself: all rows are drawn by one component
                String above = headings(tree, path.getParentPath(), known);

                Component rc = null;
                if (renderer != null) {
                    rc = renderer.getTreeCellRendererComponent(tree, node, selected, expanded, leaf, row, false);
                }

                // Check if the rendered tree row contains interactive sub-controls (e.g. CubeMX Mode panel:
                // JCheckBox, JRadioButton, JComboBox inside a JPanel row!).
                if (rc != null) {
                    int emittedSub = emitRenderedRowControls(
                            rc, physRow, row, above, selected, elementsBuf, counts, maxElements
                    );
                    if (emittedSub > 0) {
                        continue;
                    }
                }

                String label = rc != null ? extractTextRecursive(rc) : cleanText(String.valueOf(node));
                if (label.isEmpty() && node != null) {
                    label = cleanText(String.valueOf(node));
                }
                if (label.isEmpty()) continue;

                List<String> states = new ArrayList<>();
                if (tree.isEnabled()) states.add("enabled");
                if (selected) states.add("selected");
                if (!leaf) states.add(expanded ? "expanded" : "collapsed");
                emitElement(elementsBuf, counts, "tree item", label, "", "",
                        physRow, states, "unknown", row, 0, above, label, null, -1, false);
            } catch (Throwable ignored) {
            }
        }
        if (tree.getRowCount() > rowCount) {
            truncated[0] = true;
        }
    }

    /** The headings above a row of a tree, the outermost first: two groups can have the same name. */
    private static String headings(JTree tree, TreePath at, Map<TreePath, String> known) {
        int row = at == null ? -1 : tree.getRowForPath(at);
        if (row < 0) return ""; // the root, which is not shown
        String all = known.get(at);
        if (all == null) {
            String above = headings(tree, at.getParentPath(), known);
            Object node = at.getLastPathComponent();
            TreeCellRenderer renderer = tree.getCellRenderer();
            Component rc = renderer == null ? null : renderer.getTreeCellRendererComponent(tree, node, false, true, false, row, false);
            String own = rc == null ? "" : extractTextRecursive(rc);
            if (own.isEmpty()) own = cleanText(String.valueOf(node));
            all = above.isEmpty() ? own : above + " > " + own;
            known.put(at, all);
        }
        return all;
    }

    private static int emitRenderedRowControls(
            Component rc,
            Rectangle physRow,
            int row,
            String above,
            boolean selected,
            StringBuilder elementsBuf,
            int[] counts,
            int maxElements
    ) {
        // Direct check box / radio button / combo box renderer
        if (rc instanceof JCheckBox || rc instanceof JRadioButton || rc instanceof JToggleButton) {
            AbstractButton b = (AbstractButton) rc;
            String role = (b instanceof JCheckBox) ? "check box"
                    : (b instanceof JRadioButton) ? "radio button" : "toggle button";
            String label = cleanText(b.getText());
            List<String> states = new ArrayList<>();
            if (b.isEnabled()) states.add("enabled");
            if (b.isSelected()) states.add("checked");
            if (selected) states.add("selected");
            emitElement(elementsBuf, counts, role, label, "", cleanText(b.getToolTipText()),
                    physRow, states, b.isSelected() ? "true" : "false", row, 0, above, label, null, -1, false);
            return 1;
        }
        if (rc instanceof JComboBox) {
            emitComboElement((JComboBox<?>) rc, physRow, elementsBuf, counts);
            return 1;
        }
        if (!(rc instanceof Container)) {
            return 0;
        }

        // Composite JPanel row (CubeMX Mode panel: e.g. [JLabel("Channel1"), JComboBox("Disable")]
        // or [JCheckBox("Enable SAU")] or [JRadioButton("Cortex-M33 secure"), JRadioButton("Cortex-M33 non secure")]).
        Container cont = (Container) rc;
        List<JLabel> labels = new ArrayList<>();
        List<AbstractButton> buttons = new ArrayList<>();
        List<JComboBox<?>> combos = new ArrayList<>();
        List<JTable> nestedTables = new ArrayList<>();
        List<JSpinner> spinners = new ArrayList<>();
        collectSubControls(cont, labels, buttons, combos, nestedTables, spinners, 0);

        if (buttons.isEmpty() && combos.isEmpty() && nestedTables.isEmpty() && spinners.isEmpty()) {
            return 0;
        }

        // Layout the renderer component into the row's logical size ONLY if its children lack bounds,
        // strictly on the transient renderer component (never touches live CubeMX components!).
        int logW = Math.max(1, physRow.width), logH = Math.max(1, physRow.height);
        try {
            if (cont.getWidth() != logW || cont.getHeight() != logH) {
                cont.setSize(logW, logH);
                layoutTree(cont, 0);
            }
        } catch (Throwable ignored) {
        }

        StringBuilder rowLabelSb = new StringBuilder();
        for (JLabel l : labels) {
            String t = cleanText(l.getText());
            if (!t.isEmpty()) {
                if (rowLabelSb.length() > 0) rowLabelSb.append(' ');
                rowLabelSb.append(t);
            }
        }
        String rowLabel = rowLabelSb.toString();

        int emitted = 0;
        // Handle nested JTable inside JTree row (CubeMX 'Runtime contexts:' Cortex-M33 secure / non-secure table!)
        for (JTable nt : nestedTables) {
            Rectangle ntPhys = childPhysicalRect(cont, nt, physRow);
            int nr = Math.min(nt.getRowCount(), 6);
            int nc = Math.min(nt.getColumnCount(), 6);
            if (nr <= 0 || nc <= 0) continue;
            String[] nh = readTableHeaders(nt, nc);
            Point ntOrig = new Point(ntPhys.x, ntPhys.y);
            // In CubeMX's 'Runtime contexts:' row, JTableHeader sits directly above the single
            // radio/checkbox row inside physRow; if ntPhys aligns to the header top rather than
            // the body bottom, shift ntOrig.y down to the body row(s) at the bottom of physRow.
            int bodyH = 0;
            for (int r = 0; r < nr; r++) {
                bodyH += nt.getRowHeight(r);
            }
            int rowBottom = physRow.y + physRow.height;
            if (bodyH > 0 && ntOrig.y + bodyH <= rowBottom - 8) {
                ntOrig = new Point(ntPhys.x, Math.max(ntPhys.y, rowBottom - bodyH));
            }
            for (int r = 0; r < nr && counts[0] < maxElements; r++) {
                for (int c = 0; c < nc && counts[0] < maxElements; c++) {
                    CellData cd = inspectTableCell(nt, r, c, ntOrig);
                    String hdr = nh[c];
                    String cellName = !cd.name.isEmpty() ? cd.name : hdr;
                    if (cellName.isEmpty() && "unknown".equals(cd.checked)) continue;
                    List<String> states = new ArrayList<>();
                    if (cd.enabled) states.add("enabled");
                    if ("true".equals(cd.checked)) states.add("checked");
                    emitElement(elementsBuf, counts, cd.role, cellName, cd.value, cd.tip,
                            cd.physRect, states, cd.checked, r, c, hdr, rowLabel, null, -1, false);
                    emitted++;
                }
            }
        }
        for (JComboBox<?> cb : combos) {
            if (counts[0] >= maxElements) break;
            Rectangle subPhys = childPhysicalRect(cont, cb, physRow);
            Object sel = cb.getSelectedItem();
            String val = sel != null ? cleanText(String.valueOf(sel)) : "";
            int ic = Math.min(cb.getItemCount(), MAX_COMBO_ITEMS);
            List<String> items = new ArrayList<>(ic);
            for (int i = 0; i < ic; i++) {
                try {
                    Object it = cb.getItemAt(i);
                    items.add(it != null ? cleanText(String.valueOf(it)) : "");
                } catch (Throwable ignored) {
                }
            }
            List<String> states = new ArrayList<>();
            if (cb.isEnabled()) states.add("enabled");
            if (selected) states.add("selected");
            emitElement(elementsBuf, counts, "combo box", rowLabel, val, cleanText(cb.getToolTipText()),
                    subPhys, states, "unknown", row, 1, above, rowLabel, items, cb.getSelectedIndex(), false);
            emitted++;
        }

        // [JLabel("Address"), JSpinner("Disable"), JLabel("Max: 24 bits")] of FMC
        for (JSpinner sp : spinners) {
            if (counts[0] >= maxElements) break;
            String name = labels.isEmpty() ? "" : cleanText(labels.get(0).getText());
            List<String> items = new ArrayList<>();
            if (sp.getModel() instanceof javax.swing.SpinnerListModel) {
                for (Object it : ((javax.swing.SpinnerListModel) sp.getModel()).getList()) items.add(cleanText(String.valueOf(it)));
            }
            List<String> states = new ArrayList<>();
            if (sp.isEnabled()) states.add("enabled");
            if (selected) states.add("selected");
            emitElement(elementsBuf, counts, "spin box", name, cleanText(String.valueOf(sp.getValue())), cleanText(sp.getToolTipText()),
                    childPhysicalRect(cont, sp, physRow), states, "unknown", row, 1, above, name, items, -1, false);
            emitted++;
        }

        for (AbstractButton b : buttons) {
            if (counts[0] >= maxElements) break;
            Rectangle subPhys = childPhysicalRect(cont, b, physRow);
            String role = (b instanceof JCheckBox) ? "check box"
                    : (b instanceof JRadioButton) ? "radio button"
                    : (b instanceof JToggleButton) ? "toggle button" : "push button";
            String bName = cleanText(b.getText());
            if (bName.isEmpty()) bName = rowLabel;
            List<String> states = new ArrayList<>();
            if (b.isEnabled()) states.add("enabled");
            String checked = "unknown";
            if (b instanceof JCheckBox || b instanceof JRadioButton || b instanceof JToggleButton) {
                boolean sel = b.isSelected();
                checked = sel ? "true" : "false";
                if (sel) states.add("checked");
            }
            emitElement(elementsBuf, counts, role, bName, "", cleanText(b.getToolTipText()),
                    subPhys, states, checked, row, 0, above, rowLabel.isEmpty() ? bName : rowLabel, null, -1, false);
            emitted++;
        }
        return emitted;
    }

    private static void layoutTree(Container c, int depth) {
        if (depth > 6) return;
        c.doLayout();
        for (Component ch : c.getComponents()) {
            if (ch instanceof Container) {
                layoutTree((Container) ch, depth + 1);
            }
        }
    }

    private static Rectangle childPhysicalRect(Container root, Component child, Rectangle rootPhys) {
        int x = 0, y = 0;
        Component cur = child;
        int hops = 0;
        while (cur != null && cur != root && hops < 10) {
            x += cur.getX();
            y += cur.getY();
            cur = cur.getParent();
            hops++;
        }
        int w = child.getWidth();
        int h = child.getHeight();
        if (w <= 0 || h <= 0) {
            return rootPhys;
        }
        return new Rectangle(
                rootPhys.x + x,
                rootPhys.y + y,
                Math.max(4, w),
                Math.max(4, h)
        );
    }

    private static void collectSubControls(
            Container c,
            List<JLabel> labels,
            List<AbstractButton> buttons,
            List<JComboBox<?>> combos,
            List<JTable> tables,
            List<JSpinner> spinners,
            int depth
    ) {
        if (depth > 6) return;
        for (Component ch : c.getComponents()) {
            if (ch == null || !ch.isVisible()) continue;
            if (ch instanceof JTable) {
                tables.add((JTable) ch);
            } else if (ch instanceof JComboBox) {
                combos.add((JComboBox<?>) ch);
            } else if (ch instanceof JSpinner) {
                spinners.add((JSpinner) ch);
            } else if (ch instanceof AbstractButton) {
                buttons.add((AbstractButton) ch);
            } else if (ch instanceof JLabel) {
                labels.add((JLabel) ch);
            } else if (ch instanceof Container) {
                collectSubControls((Container) ch, labels, buttons, combos, tables, spinners, depth + 1);
            }
        }
    }

    private static final class CellData {
        String role = "table cell";
        String name = "";
        String value = "";
        String tip = "";
        String checked = "unknown";
        boolean enabled = true;
        boolean selected = false;
        Rectangle physRect;
    }

    private static CellData inspectTableCell(JTable table, int viewRow, int viewCol, Point tableOrigin) {
        CellData cd = new CellData();
        Rectangle cr = table.getCellRect(viewRow, viewCol, false);
        cd.physRect = new Rectangle(
                tableOrigin.x + cr.x,
                tableOrigin.y + cr.y,
                Math.max(2, cr.width),
                Math.max(2, cr.height)
        );
        cd.selected = table.isCellSelected(viewRow, viewCol);
        cd.enabled = table.isEnabled();

        Object rawVal = null;
        try {
            rawVal = table.getValueAt(viewRow, viewCol);
        } catch (Throwable ignored) {
        }

        if (rawVal instanceof Boolean) {
            cd.role = "check box";
            cd.checked = ((Boolean) rawVal) ? "true" : "false";
        } else if (rawVal != null) {
            String s = cleanText(String.valueOf(rawVal));
            // Filter out default Object.toString() noise like com.st.microxplorer...@1a2b3c
            if (!looksLikeObjectIdentity(s)) {
                cd.name = s;
            }
        }

        // Invoke cell renderer cleanly on EDT for THIS exact cell so composite renderers
        // (IPContextTable M33S/M33NS, PropertySheetTable, NVIC checkboxes) report true state!
        try {
            TableCellRenderer renderer = table.getCellRenderer(viewRow, viewCol);
            if (renderer != null) {
                Component rc = renderer.getTableCellRendererComponent(
                        table, rawVal, cd.selected, false, viewRow, viewCol);
                if (rc != null) {
                    cd.enabled = rc.isEnabled();
                    if (rc instanceof JComponent) {
                        cd.tip = cleanText(((JComponent) rc).getToolTipText());
                    }
                    extractCellFromRenderer(rc, cd, 0);
                }
            }
        } catch (Throwable ignored) {
        }

        return cd;
    }

    private static void extractCellFromRenderer(Component rc, CellData cd, int depth) {
        if (rc == null || depth > 4) return;
        if (rc instanceof JCheckBox || rc instanceof JRadioButton || rc instanceof JToggleButton) {
            AbstractButton b = (AbstractButton) rc;
            cd.role = (b instanceof JCheckBox) ? "check box"
                    : (b instanceof JRadioButton) ? "radio button" : "toggle button";
            cd.checked = b.isSelected() ? "true" : "false";
            cd.enabled = b.isEnabled();
            String bt = cleanText(b.getText());
            if (!bt.isEmpty() && cd.name.isEmpty()) cd.name = bt;
            return;
        }
        if (rc instanceof JComboBox) {
            JComboBox<?> cb = (JComboBox<?>) rc;
            cd.role = "combo box";
            Object sel = cb.getSelectedItem();
            if (sel != null) {
                String s = cleanText(String.valueOf(sel));
                if (!s.isEmpty()) cd.value = s;
            }
            return;
        }
        if (rc instanceof JTextComponent) {
            String t = cleanText(((JTextComponent) rc).getText());
            if (!t.isEmpty()) cd.value = t;
            return;
        }
        if (rc instanceof JLabel) {
            String t = cleanText(((JLabel) rc).getText());
            if (!t.isEmpty() && !looksLikeObjectIdentity(t)) {
                if (cd.name.isEmpty()) {
                    cd.name = t;
                } else if (cd.value.isEmpty() && !cd.name.equals(t)) {
                    cd.value = t;
                }
            }
            return;
        }
        if (rc instanceof Container) {
            for (Component ch : ((Container) rc).getComponents()) {
                if (ch != null && ch.isVisible()) {
                    extractCellFromRenderer(ch, cd, depth + 1);
                }
            }
        }
    }

    private static String[] readTableHeaders(JTable table, int colCount) {
        String[] headers = new String[colCount];
        JTableHeader th = table.getTableHeader();
        for (int c = 0; c < colCount; c++) {
            String h = "";
            try {
                TableColumn col = table.getColumnModel().getColumn(c);
                Object hv = col.getHeaderValue();
                if (hv != null) h = cleanText(String.valueOf(hv));
            } catch (Throwable ignored) {
            }
            if (h.isEmpty()) {
                try {
                    h = cleanText(table.getColumnName(c));
                } catch (Throwable ignored) {
                }
            }
            headers[c] = h;
        }
        return headers;
    }

    private static void emitTableElements(
            JTable table,
            Rectangle scopeRect,
            boolean interactiveOnly,
            int maxElements,
            int maxTableRows,
            StringBuilder elementsBuf,
            int[] counts,
            boolean[] truncated
    ) {
        Rectangle tableBounds = screenBounds(table);
        if (tableBounds == null) return;
        Rectangle visRect = table.getVisibleRect();
        if (visRect == null || visRect.isEmpty() || visRect.width <= 1 || visRect.height <= 1) {
            return;
        }
        int rowCount = table.getRowCount();
        int colCount = Math.min(table.getColumnCount(), MAX_TABLE_COLS_DEFAULT);
        if (colCount <= 0) return;

        // Emit the table element itself: the part in view, because another pane may be where the rest of it would be
        Rectangle inView = new Rectangle(tableBounds.x + visRect.x, tableBounds.y + visRect.y, visRect.width, visRect.height);
        List<String> tableStates = basicStates(table);
        tableStates.remove("hidden");
        emitElement(elementsBuf, counts, "table", cleanText(table.getName()), "", cleanText(table.getToolTipText()),
                inView, tableStates, "unknown", -1, -1, "", "", null, -1, false);

        if (rowCount <= 0) return;

        String[] headers = readTableHeaders(table, colCount);
        Point origin = table.getLocationOnScreen();

        int firstRow = 0;
        int lastRow = Math.min(rowCount - 1, maxTableRows - 1);
        int r0 = table.rowAtPoint(new Point(visRect.x + 2, visRect.y + 2));
        int r1 = table.rowAtPoint(new Point(visRect.x + 2, visRect.y + Math.max(2, visRect.height - 2)));
        if (r0 >= 0) firstRow = r0;
        if (r1 >= firstRow) lastRow = Math.min(r1, firstRow + maxTableRows - 1);

        for (int r = firstRow; r <= lastRow && counts[0] < maxElements; r++) {
            Rectangle rowCheck = table.getCellRect(r, 0, false);
            // a click goes to the middle of a cell; when that is hidden it would hit what lies over it
            if (!visRect.contains(visRect.x, rowCheck.y + rowCheck.height / 2)) continue;
            String rowLabel = "";
            for (int c = 0; c < colCount && counts[0] < maxElements; c++) {
                CellData cd = inspectTableCell(table, r, c, origin);
                if (c == 0) {
                    rowLabel = !cd.name.isEmpty() ? cd.name : cd.value;
                }
                Rectangle cell = table.getCellRect(r, c, false);
                if (scopeRect != null && !cd.physRect.intersects(scopeRect)) {
                    continue;
                }
                String colHeader = headers[c];
                String displayName = cd.name;
                if (displayName.isEmpty() && !"unknown".equals(cd.checked) && !rowLabel.isEmpty()) {
                    displayName = !colHeader.isEmpty() ? (rowLabel + " [" + colHeader + "]") : rowLabel;
                }
                if (displayName.isEmpty() && cd.value.isEmpty() && "unknown".equals(cd.checked)) {
                    continue;
                }
                List<String> states = new ArrayList<>();
                if (cd.enabled) states.add("enabled");
                if (cd.selected) states.add("selected");
                if ("true".equals(cd.checked)) states.add("checked");
                if (table.isCellEditable(r, c)) states.add("editable");
                if (!visRect.contains(cell.x + cell.width / 2, visRect.y)) states.add("hidden"); // to the side

                emitElement(elementsBuf, counts, cd.role, displayName, cd.value, cd.tip,
                        cd.physRect, states, cd.checked, r, c, colHeader, rowLabel, null, -1, false);
            }
        }
        if (lastRow + 1 < rowCount) {
            truncated[0] = true;
        }
    }

    private static void appendTableJson(StringBuilder sb, JTable table, int maxRows, Rectangle scopeRect) {
        Rectangle tableBounds = screenBounds(table);
        // its full height, but no wider than the panes around it: the caller tells by this which pane it is in
        for (Container c = table.getParent(); tableBounds != null && c != null; c = c.getParent()) {
            Rectangle in = screenBounds(c);
            if (in != null) tableBounds = tableBounds.intersection(new Rectangle(in.x, tableBounds.y, in.width, tableBounds.height));
        }
        int rowCount = table.getRowCount();
        int colCount = Math.min(table.getColumnCount(), MAX_TABLE_COLS_DEFAULT);
        String[] headers = readTableHeaders(table, colCount);
        Point origin = table.getLocationOnScreen();
        int rowsToRead = Math.min(rowCount, Math.max(0, maxRows));

        sb.append("{\"name\":").append(js(cleanText(table.getName())))
          .append(",\"class_name\":").append(js(table.getClass().getSimpleName()))
          .append(",\"row_count\":").append(rowCount)
          .append(",\"col_count\":").append(colCount)
          .append(",\"truncated\":").append(rowCount > rowsToRead)
          .append(",\"truncation_reason\":").append(js(rowCount > rowsToRead ? "max_rows" : ""));

        if (tableBounds != null) {
            sb.append(",\"table_rect\":{\"x\":").append(tableBounds.x)
              .append(",\"y\":").append(tableBounds.y)
              .append(",\"width\":").append(tableBounds.width)
              .append(",\"height\":").append(tableBounds.height).append('}');
        } else {
            sb.append(",\"table_rect\":{\"x\":0,\"y\":0,\"width\":0,\"height\":0}");
        }

        sb.append(",\"headers\":[");
        for (int c = 0; c < colCount; c++) {
            if (c > 0) sb.append(',');
            sb.append(js(headers[c]));
        }
        sb.append("],\"rows\":[");

        for (int r = 0; r < rowsToRead; r++) {
            if (r > 0) sb.append(',');
            sb.append('[');
            String rowLabel = "";
            for (int c = 0; c < colCount; c++) {
                if (c > 0) sb.append(',');
                CellData cd = inspectTableCell(table, r, c, origin);
                if (c == 0) rowLabel = !cd.name.isEmpty() ? cd.name : cd.value;
                String cellText = !cd.value.isEmpty() ? cd.value : cd.name;
                sb.append("{\"table\":").append(System.identityHashCode(table)) // for /show
                  .append(",\"row\":").append(r)
                  .append(",\"col\":").append(c)
                  .append(",\"col_header\":").append(js(headers[c]))
                  .append(",\"row_label\":").append(js(rowLabel))
                  .append(",\"role\":").append(js(cd.role))
                  .append(",\"name\":").append(js(cd.name))
                  .append(",\"value\":").append(js(cd.value))
                  .append(",\"text\":").append(js(cellText))
                  .append(",\"checked_state\":").append(js(cd.checked))
                  .append(",\"enabled\":").append(cd.enabled)
                  .append(",\"selected\":").append(cd.selected)
                  .append(",\"editable\":").append(table.isCellEditable(r, c))
                  .append(",\"screen_rect\":{\"x\":").append(cd.physRect.x)
                  .append(",\"y\":").append(cd.physRect.y)
                  .append(",\"width\":").append(cd.physRect.width)
                  .append(",\"height\":").append(cd.physRect.height).append('}')
                  .append(",\"screen_x\":").append(cd.physRect.x + cd.physRect.width / 2)
                  .append(",\"screen_y\":").append(cd.physRect.y + cd.physRect.height / 2)
                  .append('}');
            }
            sb.append(']');
        }
        sb.append("]}");
    }

    private static void appendBasicElement(StringBuilder sb, Component c, Rectangle r, Container parent) {
        String role = (c instanceof JTextComponent) ? "text"
                : (c instanceof JComboBox) ? "combo box"
                : (c instanceof JCheckBox) ? "check box"
                : (c instanceof JRadioButton) ? "radio button"
                : (c instanceof AbstractButton) ? "push button"
                : (c instanceof JTable) ? "table"
                : (c instanceof JTree) ? "tree"
                : (c instanceof JLabel) ? "label" : "panel";
        String val = (c instanceof JTextComponent) ? safeText(((JTextComponent) c).getText())
                : (c instanceof JComboBox && ((JComboBox<?>) c).getSelectedItem() != null)
                        ? cleanText(String.valueOf(((JComboBox<?>) c).getSelectedItem())) : "";
        String name = (c instanceof AbstractButton) ? cleanText(((AbstractButton) c).getText())
                : (c instanceof JLabel) ? cleanText(((JLabel) c).getText())
                : cleanText(c.getName());
        sb.append("{\"role\":").append(js(role))
          .append(",\"name\":").append(js(name))
          .append(",\"value\":").append(js(val))
          .append(",\"rect\":{\"x\":").append(r.x)
          .append(",\"y\":").append(r.y)
          .append(",\"width\":").append(r.width)
          .append(",\"height\":").append(r.height).append("}}");
    }

    private static void emitElement(
            StringBuilder sb,
            int[] counts,
            String role,
            String name,
            String value,
            String desc,
            Rectangle rect,
            List<String> states,
            String checkedState,
            int row,
            int col,
            String colHeader,
            String rowLabel,
            List<String> items,
            int selectedIndex,
            boolean rectDerived
    ) {
        if (counts[0] > 0) sb.append(',');
        counts[0]++;
        sb.append("{\"role\":").append(js(role))
          .append(",\"name\":").append(js(name))
          .append(",\"value\":").append(js(value))
          .append(",\"desc\":").append(js(desc))
          .append(",\"rect\":{\"x\":").append(rect.x)
          .append(",\"y\":").append(rect.y)
          .append(",\"width\":").append(rect.width)
          .append(",\"height\":").append(rect.height).append('}')
          .append(",\"checked_state\":").append(js(checkedState))
          .append(",\"rect_derived\":").append(rectDerived)
          .append(",\"row\":").append(row)
          .append(",\"col\":").append(col)
          .append(",\"col_header\":").append(js(colHeader))
          .append(",\"row_label\":").append(js(rowLabel))
          .append(",\"states\":[");
        for (int i = 0; i < states.size(); i++) {
            if (i > 0) sb.append(',');
            sb.append(js(states.get(i)));
        }
        sb.append(']');
        if (items != null) {
            sb.append(",\"items\":[");
            for (int i = 0; i < items.size(); i++) {
                if (i > 0) sb.append(',');
                sb.append(js(items.get(i)));
            }
            sb.append("],\"selected_index\":").append(selectedIndex);
        }
        sb.append('}');
    }

    private static List<String> basicStates(Component c) {
        List<String> s = new ArrayList<>(4);
        if (c.isEnabled()) s.add("enabled");
        if (c.isFocusable()) s.add("focusable");
        if (c.isFocusOwner()) s.add("focused");
        if (c.isShowing()) s.add("showing");
        // a click goes to its middle; in a pane that is scrolled another one may be there
        if (c.isShowing() && c instanceof javax.swing.JComponent
                && !((javax.swing.JComponent) c).getVisibleRect().contains(c.getWidth() / 2, c.getHeight() / 2)) s.add("hidden");
        return s;
    }

    private static boolean isPopupWindow(Window w) {
        if (w instanceof JWindow) return true;
        String cn = w.getClass().getName();
        return cn.contains("Popup") && !(w instanceof Frame) && !(w instanceof Dialog);
    }

    private static String windowTitle(Window w) {
        if (w instanceof Frame) {
            String t = ((Frame) w).getTitle();
            return t != null ? t : "";
        }
        if (w instanceof Dialog) {
            String t = ((Dialog) w).getTitle();
            return t != null ? t : "";
        }
        return "";
    }

    private static Rectangle screenBounds(Component c) {
        try {
            Point p = c.getLocationOnScreen();
            Dimension d = c.getSize();
            if (d == null || d.width <= 0 || d.height <= 0) return null;
            return new Rectangle(
                    p.x,
                    p.y,
                    Math.max(1, d.width),
                    Math.max(1, d.height)
            );
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static String extractTextRecursive(Component c) {
        if (c == null) return "";
        if (c instanceof JLabel) return cleanText(((JLabel) c).getText());
        if (c instanceof AbstractButton) return cleanText(((AbstractButton) c).getText());
        if (c instanceof JTextComponent) return cleanText(((JTextComponent) c).getText());
        if (c instanceof Container) {
            StringBuilder sb = new StringBuilder();
            for (Component ch : ((Container) c).getComponents()) {
                String t = extractTextRecursive(ch);
                if (!t.isEmpty()) {
                    if (sb.length() > 0) sb.append(' ');
                    sb.append(t);
                }
            }
            return sb.toString();
        }
        return "";
    }

    private static boolean looksLikeObjectIdentity(String s) {
        int at = s.lastIndexOf('@');
        if (at <= 0 || at >= s.length() - 4) return false;
        String prefix = s.substring(0, at);
        if (!prefix.contains(".")) return false;
        for (int i = at + 1; i < s.length(); i++) {
            char ch = s.charAt(i);
            boolean hex = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f') || (ch >= 'A' && ch <= 'F');
            if (!hex) return false;
        }
        return true;
    }

    private static String stripHtml(String raw, int limit) {
        String s = raw;
        if (s.indexOf('<') >= 0 && s.indexOf('>') > s.indexOf('<')) {
            s = s.replaceAll("(?is)<head\\b[^>]*>.*?</head>", " ")
                 .replaceAll("(?is)<style\\b[^>]*>.*?</style>", " ")
                 .replaceAll("(?i)<br\\s*/?>", " ")
                 .replaceAll("<[^>]+>", " ")
                 .replace("&#160;", " ")
                 .replace("&nbsp;", " ")
                 .replace("&amp;", "&")
                 .replace("&lt;", "<")
                 .replace("&gt;", ">");
        }
        s = s.replace('\u00A0', ' ').replaceAll("\\s+", " ").trim();
        return s.length() > limit ? s.substring(0, limit) : s;
    }

    private static String safeText(String raw) {
        if (raw == null) return "";
        String s = raw.trim();
        if (s.length() >= 5 && s.substring(0, 5).equalsIgnoreCase("<html")) {
            // Keep the <html> marker (runner uses it to locate parameter help panes) while stripping
            // verbose <head>/<style> boilerplate before truncating so long dialog warnings stay intact.
            return "<html>" + stripHtml(s, MAX_HTML_LEN);
        }
        return s.length() > MAX_STRING_LEN ? s.substring(0, MAX_STRING_LEN) : s;
    }

    private static String cleanText(String raw) {
        if (raw == null || raw.isEmpty()) return "";
        return stripHtml(raw, MAX_STRING_LEN);
    }

    private static int parseInt(String v, int def) {
        if (v == null || v.isEmpty()) return def;
        try {
            return Integer.parseInt(v.trim());
        } catch (NumberFormatException ignored) {
            return def;
        }
    }

    private static String fmtNum(double v) {
        return String.format(java.util.Locale.ROOT, "%.2f", v);
    }

    private static String js(String s) {
        if (s == null) return "\"\"";
        StringBuilder sb = new StringBuilder(s.length() + 2);
        sb.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"': sb.append("\\\""); break;
                case '\\': sb.append("\\\\"); break;
                case '\b': sb.append("\\b"); break;
                case '\f': sb.append("\\f"); break;
                case '\n': sb.append("\\n"); break;
                case '\r': sb.append("\\r"); break;
                case '\t': sb.append("\\t"); break;
                default:
                    if (c < 0x20) {
                        sb.append(String.format("\\u%04x", (int) c));
                    } else {
                        sb.append(c);
                    }
            }
        }
        sb.append('"');
        return sb.toString();
    }
}
