package tv.tenfoot.launcher;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

/**
 * Android's answers about an update, which only a Java class can receive
 * (crates/launcherd/src/platform/android/installer.rs asks and reads the file).
 */
public final class InstallResult extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (Intent.ACTION_MY_PACKAGE_REPLACED.equals(intent.getAction())) {
            // The update ended the app. Android may refuse this; then the person opens Tenfoot again.
            Intent open = context.getPackageManager().getLeanbackLaunchIntentForPackage(context.getPackageName());
            start(context, open);
            return;
        }
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            start(context, intent.<Intent>getParcelableExtra(Intent.EXTRA_INTENT));
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            String text = status + "\n" + intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            // Written under another name first, so a half-written answer is never read.
            File part = new File(context.getFilesDir(), "install-result.part");
            try (FileOutputStream out = new FileOutputStream(part)) {
                out.write(text.getBytes(StandardCharsets.UTF_8));
            } catch (IOException e) {
                return;
            }
            part.renameTo(new File(context.getFilesDir(), "install-result"));
        }
    }

    private static void start(Context context, Intent intent) {
        if (intent != null) {
            context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }
}
