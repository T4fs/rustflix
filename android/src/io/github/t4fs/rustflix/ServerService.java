package io.github.t4fs.rustflix;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.net.SocketException;
import java.util.Collections;

/** Keeps the server running while other apps are used or the screen is off. Its notification shows the address. */
public final class ServerService extends Service {
    static final String STOP = "io.github.t4fs.rustflix.STOP";
    private static final String CHANNEL = "server";
    private static final int ID = 1;

    private final Server server = new Server();
    private final Handler handler = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock awake;
    private WifiManager.WifiLock wifi;
    private WifiManager.MulticastLock names;
    private ConnectivityManager.NetworkCallback changes;
    private String shown = "";

    /** The address changes with the network, and a hotspot does not announce itself. */
    private final Runnable look = new Runnable() {
        @Override public void run() {
            refresh();
            handler.postDelayed(this, 15000);
        }
    };

    static void start(Context context) {
        Intent intent = new Intent(context, ServerService.class);
        if (Build.VERSION.SDK_INT >= 26) { context.startForegroundService(intent); } else { context.startService(intent); }
    }

    @Override public void onCreate() {
        super.onCreate();
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationChannel channel = new NotificationChannel(CHANNEL, getString(R.string.channel), NotificationManager.IMPORTANCE_LOW);
            channel.setShowBadge(false);
            getSystemService(NotificationManager.class).createNotificationChannel(channel);
        }
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && STOP.equals(intent.getAction())) {
            shutDown();
            return START_NOT_STICKY;
        }
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else {
            startForeground(ID, notification());
        }
        hold();
        server.start(getApplicationContext());
        handler.removeCallbacks(look);
        handler.post(look);
        return START_STICKY;
    }

    /** Without these, the phone would fall asleep in the middle of a film on another screen. */
    @SuppressWarnings("deprecation")
    private void hold() {
        if (awake != null) { return; }
        awake = ((PowerManager) getSystemService(POWER_SERVICE)).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rustflix:server");
        awake.acquire();
        WifiManager manager = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE);
        if (manager != null) {
            wifi = manager.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "rustflix:server");
            wifi.acquire();
            names = manager.createMulticastLock("rustflix:names");
            names.acquire();
        }
        changes = new ConnectivityManager.NetworkCallback() {
            @Override public void onAvailable(Network n) { handler.post(look); }
            @Override public void onLost(Network n) { handler.post(look); }
        };
        ConnectivityManager networks = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        if (networks != null) { networks.registerNetworkCallback(new android.net.NetworkRequest.Builder().build(), changes); }
    }

    private void shutDown() {
        handler.removeCallbacks(look);
        server.stop();
        stopForeground(true);
        stopSelf();
    }

    @Override public void onDestroy() {
        handler.removeCallbacks(look);
        server.stop();
        if (awake != null && awake.isHeld()) { awake.release(); }
        if (wifi != null && wifi.isHeld()) { wifi.release(); }
        if (names != null && names.isHeld()) { names.release(); }
        ConnectivityManager networks = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        if (changes != null && networks != null) { networks.unregisterNetworkCallback(changes); }
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) { return null; }

    private void refresh() {
        handler.removeCallbacks(look);
        handler.postDelayed(look, 15000);
        String now = homeAddress() + Server.port;
        if (!now.equals(shown)) {
            shown = now;
            getSystemService(NotificationManager.class).notify(ID, notification());
        }
    }

    private Notification notification() {
        int fixed = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), fixed);
        PendingIntent stop = PendingIntent.getService(this, 1, new Intent(this, ServerService.class).setAction(STOP), fixed);
        String home = homeAddress();
        String text = home.isEmpty() ? getString(R.string.no_network) : getString(R.string.open_there, home + ":" + (Server.port == 0 ? 8080 : Server.port));
        @SuppressWarnings("deprecation")
        Notification.Builder b = Build.VERSION.SDK_INT >= 26 ? new Notification.Builder(this, CHANNEL) : new Notification.Builder(this).setPriority(Notification.PRIORITY_LOW);
        b.setSmallIcon(R.mipmap.icon_note).setColor(0xff6ca4ff).setContentTitle(getString(R.string.running)).setContentText(text)
            .setStyle(new Notification.BigTextStyle().bigText(text)).setContentIntent(open).setOngoing(true).setShowWhen(false)
            .addAction(new Notification.Action.Builder(null, getString(R.string.stop), stop).build());
        if (Build.VERSION.SDK_INT >= 31) { b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE); }
        return b.build();
    }

    /** The address in the Wi-Fi or in the hotspot of this phone; the mobile network does not count. Same rules as in discovery.rs. */
    static String homeAddress() {
        String[][] kinds = {{"wlan"}, {"ap", "swlan", "softap", "wifi", "p2p"}, {"eth", "usb", "rndis", "ncm", "bt-pan"}};
        String best = "";
        int rank = kinds.length;
        try {
            for (NetworkInterface card : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                for (int k = 0; k < rank; k++) {
                    boolean fits = false;
                    for (String name : kinds[k]) { fits |= card.getName().startsWith(name); }
                    if (!fits) { continue; }
                    for (InetAddress a : Collections.list(card.getInetAddresses())) {
                        if (a instanceof Inet4Address && a.isSiteLocalAddress()) { best = a.getHostAddress(); rank = k; }
                    }
                }
            }
        } catch (SocketException | NullPointerException e) {
            return "";
        }
        return best;
    }
}
