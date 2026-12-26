package io.github.t4fs.rustflix;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.webkit.DownloadListener;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;

/** Shows the pages of the server on this phone, the same ones that other devices open in their browser. */
public final class MainActivity extends Activity {
    private static final int VIDEOS = 1, NOTES = 2, FILE = 3;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private FrameLayout root;
    private WebView web;
    private LinearLayout cover;
    private TextView words;
    private ProgressBar wheel;
    private Button again;
    private View film;
    private WebChromeClient.CustomViewCallback filmDone;
    private ValueCallback<Uri[]> chosen;
    private boolean open, waiting;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        root = new FrameLayout(this);
        root.setBackgroundColor(getColor(R.color.page));
        web = new WebView(this);
        web.setBackgroundColor(getColor(R.color.page));
        web.setVisibility(View.INVISIBLE);
        root.addView(web, full());
        root.addView(cover(), full());
        setContentView(root);
        prepare();
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != PackageManager.PERMISSION_GRANTED && state == null) {
            // Only for the notification that shows the address and the Stop button; everything works without it.
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, NOTES);
        }
        begin();
    }

    private static FrameLayout.LayoutParams full() {
        return new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    private int points(int dp) { return Math.round(dp * getResources().getDisplayMetrics().density); }

    /** The logo while the server starts, or what went wrong. */
    private View cover() {
        cover = new LinearLayout(this);
        cover.setOrientation(LinearLayout.VERTICAL);
        cover.setGravity(Gravity.CENTER);
        cover.setBackgroundColor(getColor(R.color.page));
        cover.setPadding(points(28), 0, points(28), 0);
        ImageView star = new ImageView(this);
        star.setImageResource(R.mipmap.star);
        cover.addView(star, new LinearLayout.LayoutParams(points(132), points(132)));
        wheel = new ProgressBar(this);
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(points(34), points(34));
        place.topMargin = points(18);
        cover.addView(wheel, place);
        words = new TextView(this);
        words.setTextColor(0xffdcdce2);
        words.setTextSize(16);
        words.setGravity(Gravity.CENTER);
        words.setPadding(0, points(16), 0, points(16));
        words.setText(R.string.starting);
        cover.addView(words);
        again = new Button(this);
        again.setText(R.string.again);
        again.setVisibility(View.GONE);
        again.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) { begin(); }
        });
        cover.addView(again, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return cover;
    }

    /** Starts the server if it does not run yet, and opens its page as soon as it answers. */
    private void begin() {
        if (waiting) { return; }
        waiting = true;
        open = false;
        words.setText(R.string.starting);
        wheel.setVisibility(View.VISIBLE);
        again.setVisibility(View.GONE);
        cover.setVisibility(View.VISIBLE);
        Server.problem = null;
        ServerService.start(this);
        new Thread(new Runnable() {
            @Override public void run() {
                while (!isDestroyed() && Server.problem == null && !Server.answers()) {
                    try { Thread.sleep(120); } catch (InterruptedException e) { return; }
                }
                handler.post(new Runnable() {
                    @Override public void run() { started(); }
                });
            }
        }, "waiting").start();
    }

    private void started() {
        waiting = false;
        if (isDestroyed()) { return; }
        if (Server.problem != null) {
            words.setText(getString(R.string.failed) + "\n\n" + Server.problem);
            wheel.setVisibility(View.GONE);
            again.setVisibility(View.VISIBLE);
            return;
        }
        web.loadUrl(Server.address() + "/");
    }

    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    private void prepare() {
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        // The next episode starts by itself.
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setTextZoom(100);
        web.addJavascriptInterface(new Phone(), "RustflixApp");
        web.setOverScrollMode(View.OVER_SCROLL_NEVER);
        web.setWebViewClient(new Pages());
        web.setWebChromeClient(new Chrome());
        web.setDownloadListener(new DownloadListener() {
            @Override public void onDownloadStart(String url, String agent, String disposition, String type, long length) { outside(Uri.parse(url)); }
        });
    }

    private void outside(Uri address) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, address));
        } catch (ActivityNotFoundException e) {
            android.widget.Toast.makeText(this, address.toString(), android.widget.Toast.LENGTH_LONG).show();
        }
    }

    /** Called by the pages, see `RustflixApp` in web/src/js. */
    private final class Phone {
        /** Asks for the videos of this phone. The page hears `rfVideos(true or false)`. */
        @JavascriptInterface public void askForVideos() {
            handler.post(new Runnable() {
                @Override public void run() {
                    if (Server.mayReadVideos(MainActivity.this)) { tell(true); } else { requestPermissions(new String[] {Server.videoPermission()}, VIDEOS); }
                }
            });
        }
    }

    private void tell(boolean allowed) { web.evaluateJavascript("window.rfVideos && rfVideos(" + allowed + ")", null); }

    @Override public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        if (code == VIDEOS) { tell(results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED); }
    }

    private final class Pages extends WebViewClient {
        @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri to = request.getUrl();
            if ("127.0.0.1".equals(to.getHost()) || "localhost".equals(to.getHost())) { return false; }
            outside(to);
            return true;
        }

        @Override public void onPageFinished(WebView view, String url) {
            if (open || !url.startsWith("http")) { return; }
            open = true;
            view.clearHistory();
            view.setVisibility(View.VISIBLE);
            view.requestFocus();
            cover.animate().alpha(0).setDuration(220).withEndAction(new Runnable() {
                @Override public void run() { cover.setVisibility(View.GONE); cover.setAlpha(1); }
            });
        }

        @Override public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
            // The server was stopped with the button in the notification.
            if (request.isForMainFrame()) { view.setVisibility(View.INVISIBLE); begin(); }
        }

        @Override public boolean onRenderProcessGone(WebView view, android.webkit.RenderProcessGoneDetail detail) {
            // Android took the memory of the page away. The server is a process of its own and goes on.
            root.removeView(view);
            view.destroy();
            web = new WebView(MainActivity.this);
            web.setBackgroundColor(getColor(R.color.page));
            root.addView(web, 0, full());
            prepare();
            begin();
            return true;
        }
    }

    private final class Chrome extends WebChromeClient {
        @Override public void onShowCustomView(View view, CustomViewCallback done) {
            if (film != null) { done.onCustomViewHidden(); return; }
            film = view;
            filmDone = done;
            film.setBackgroundColor(0xff000000);
            root.addView(film, full());
            web.setVisibility(View.INVISIBLE);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
            bars(false);
        }

        @Override public void onHideCustomView() {
            if (film == null) { return; }
            root.removeView(film);
            film = null;
            filmDone.onCustomViewHidden();
            web.setVisibility(View.VISIBLE);
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
            bars(true);
        }

        /** Without this, Android draws a large grey play button before a video starts. */
        @Override public Bitmap getDefaultVideoPoster() { return Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888); }

        @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
            if (chosen != null) { chosen.onReceiveValue(null); }
            chosen = callback;
            try {
                startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), FILE);
            } catch (ActivityNotFoundException e) {
                chosen = null;
                return false;
            }
            return true;
        }
    }

    @Override protected void onActivityResult(int code, int result, Intent data) {
        if (code == FILE && chosen != null) {
            chosen.onReceiveValue(result == RESULT_OK && data != null && data.getData() != null ? new Uri[] {data.getData()} : null);
            chosen = null;
        }
    }

    @SuppressWarnings("deprecation")
    private void bars(boolean shown) {
        getWindow().getDecorView().setSystemUiVisibility(shown ? View.SYSTEM_UI_FLAG_VISIBLE
            : View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams p = getWindow().getAttributes();
            p.layoutInDisplayCutoutMode = shown ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(p);
        }
    }

    @SuppressWarnings("deprecation")
    @Override public void onBackPressed() {
        if (film != null) {
            web.evaluateJavascript("document.exitFullscreen ? document.exitFullscreen() : document.webkitExitFullscreen()", null);
        } else if (open && web.canGoBack()) {
            web.goBack();
        } else {
            // Out of the way, while the server goes on for the other devices.
            moveTaskToBack(true);
        }
    }

    @Override protected void onResume() {
        super.onResume();
        web.onResume();
        if (open && Server.port == 0) { begin(); }
    }

    /** Out of sight, the video on this phone pauses; what other devices watch does not. */
    @Override protected void onStop() {
        web.evaluateJavascript("[].forEach.call(document.querySelectorAll('video'), function (v) { v.pause(); })", null);
        web.onPause();
        super.onStop();
    }

    @Override protected void onDestroy() {
        root.removeAllViews();
        web.destroy();
        super.onDestroy();
    }
}
