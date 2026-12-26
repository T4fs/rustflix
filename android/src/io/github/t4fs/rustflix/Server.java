package io.github.t4fs.rustflix;

import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Environment;
import android.util.Log;
import java.io.BufferedReader;
import java.io.File;
import java.io.IOException;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.Map;

/** The Rustflix server: the same program as on a PC, started as a process of this app. */
final class Server {
    static final String TAG = "Rustflix";
    /** 0 until the server has a port. */
    static volatile int port;
    /** What went wrong, or null. */
    static volatile String problem;

    private static final ArrayDeque<String> said = new ArrayDeque<>();
    private Process process;
    private volatile boolean wanted;

    static String address() { return "http://127.0.0.1:" + port; }

    synchronized void start(final Context context) {
        if (wanted) { return; }
        wanted = true;
        problem = null;
        new Thread(new Runnable() {
            @Override public void run() { keepRunning(context); }
        }, "server").start();
    }

    synchronized void stop() {
        wanted = false;
        port = 0;
        if (process != null) { process.destroy(); }
    }

    /** Starts the server, and again if it should ever end by itself. Three quick ends in a row mean it cannot run here. */
    private void keepRunning(Context context) {
        int quick = 0;
        while (wanted) {
            long began = System.currentTimeMillis();
            try {
                int free = freePort();
                synchronized (this) {
                    if (!wanted) { return; }
                    process = prepare(context, free).start();
                }
                port = free;
                listen(process);
                process.waitFor();
            } catch (IOException | InterruptedException e) {
                remember(String.valueOf(e.getMessage()));
            }
            port = 0;
            quick = System.currentTimeMillis() - began < 10000 ? quick + 1 : 0;
            if (wanted && quick == 3) {
                wanted = false;
                synchronized (said) { problem = said.isEmpty() ? "No reason given" : said.peekLast(); }
            }
        }
    }

    private static ProcessBuilder prepare(Context context, int port) {
        String programs = context.getApplicationInfo().nativeLibraryDir;
        File data = new File(context.getFilesDir(), "data");
        // Converted video can take some space, and the system may empty this folder when it needs room.
        File cache = context.getExternalCacheDir() != null ? context.getExternalCacheDir() : context.getCacheDir();
        ProcessBuilder builder = new ProcessBuilder(programs + "/librustflix.so");
        builder.directory(context.getFilesDir());
        builder.redirectErrorStream(true);
        Map<String, String> env = builder.environment();
        env.put("RUSTFLIX_PORT", String.valueOf(port));
        env.put("RUSTFLIX_DATA_DIR", data.getPath());
        env.put("RUSTFLIX_CACHE_DIR", new File(cache, "rustflix").getPath());
        env.put("RUSTFLIX_FFMPEG", programs + "/libffmpeg.so");
        env.put("RUSTFLIX_FFPROBE", programs + "/libffprobe.so");
        env.put("RUSTFLIX_FOLDERS", storage(context));
        env.put("LD_LIBRARY_PATH", programs);
        env.put("TMPDIR", context.getCacheDir().getPath());
        env.put("HOME", context.getFilesDir().getPath());
        return builder;
    }

    /** The storage of the phone and its memory cards, separated by colons. */
    private static String storage(Context context) {
        StringBuilder all = new StringBuilder(Environment.getExternalStorageDirectory().getPath());
        for (File own : context.getExternalFilesDirs(null)) {
            int end = own == null ? -1 : own.getPath().indexOf("/Android/data/");
            String root = end < 0 ? "" : own.getPath().substring(0, end);
            if (!root.isEmpty() && all.indexOf(root) < 0) { all.append(':').append(root); }
        }
        return all.toString();
    }

    /** 8080 if possible, so that the address stays the same. */
    private static int freePort() throws IOException {
        for (int p = 8080; p < 8100; p++) {
            try (ServerSocket s = new ServerSocket()) {
                s.setReuseAddress(true);
                s.bind(new InetSocketAddress(InetAddress.getByName("0.0.0.0"), p));
                return p;
            } catch (IOException e) {
                Log.i(TAG, "Port " + p + " is taken");
            }
        }
        throw new IOException("No free port between 8080 and 8099");
    }

    /** Passes on what the server prints, and keeps the last lines for an error message. */
    private static void listen(Process process) throws IOException {
        try (BufferedReader lines = new BufferedReader(new InputStreamReader(process.getInputStream(), StandardCharsets.UTF_8))) {
            for (String line = lines.readLine(); line != null; line = lines.readLine()) {
                if (!line.trim().isEmpty()) { remember(line.trim()); }
            }
        }
    }

    private static void remember(String line) {
        Log.i(TAG, line);
        synchronized (said) {
            said.addLast(line);
            if (said.size() > 40) { said.removeFirst(); }
        }
    }

    /** Whether the server answers yet. Not for the main thread. */
    static boolean answers() {
        if (port == 0) { return false; }
        try {
            HttpURLConnection c = (HttpURLConnection) new URL(address() + "/api/sources").openConnection();
            c.setConnectTimeout(1000);
            c.setReadTimeout(3000);
            boolean ok = c.getResponseCode() == 200;
            c.disconnect();
            return ok;
        } catch (IOException e) {
            return false;
        }
    }

    /** The permission this version of Android has for reading videos. */
    static String videoPermission() {
        return Build.VERSION.SDK_INT >= 33 ? "android.permission.READ_MEDIA_VIDEO" : "android.permission.READ_EXTERNAL_STORAGE";
    }

    static boolean mayReadVideos(Context context) {
        return context.checkSelfPermission(videoPermission()) == PackageManager.PERMISSION_GRANTED;
    }
}
