//! The apps on this TV: listing them and starting one.

use std::collections::BTreeSet;
use std::sync::Mutex;

use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use launcher_core::android::{component, java, package_manager, split_id, text};
use launcher_core::protocol::{InstalledApp, InstalledKind};

use crate::platform::AppScan;

const MAIN: &str = "android.intent.action.MAIN";
/// Best first: the screen an app made for a TV, then its ordinary one.
const CATEGORIES: [&str; 2] = ["android.intent.category.LEANBACK_LAUNCHER", "android.intent.category.LAUNCHER"];
/// `FLAG_ACTIVITY_NEW_TASK | FLAG_ACTIVITY_RESET_TASK_IF_NEEDED`: what
/// Android's own home screens use, so an app that is still open comes back.
const AS_HOME_SCREENS_DO: i32 = 0x1020_0000;

#[derive(Default)]
pub struct AndroidAppScan {
    seen: Mutex<Option<BTreeSet<String>>>,
}

impl AppScan for AndroidAppScan {
    fn installed(&self) -> (Vec<InstalledApp>, Option<String>) {
        match java(list) {
            Ok(apps) => {
                if let Ok(mut seen) = self.seen.lock() {
                    *seen = Some(apps.iter().map(|a| a.target.clone()).collect());
                }
                (apps, None)
            }
            Err(e) => (Vec::new(), Some(format!("The apps on this TV could not be listed ({e})."))),
        }
    }
    fn find_program(&self, _: &[String]) -> Option<String> {
        None
    }
    fn known_store_app(&self, id: &str) -> Option<bool> {
        self.seen.lock().ok()?.as_ref().map(|seen| seen.contains(id))
    }
}

fn list<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<Vec<InstalledApp>> {
    let packages = package_manager(env, context)?;
    let own = env.call_method(context, jni_str!("getPackageName"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
    let mut taken = BTreeSet::from([text(env, &own)?]);
    let mut apps = Vec::new();
    for category in CATEGORIES {
        let intent = intent(env, category)?;
        let sig = jni_sig!("(Landroid/content/Intent;I)Ljava/util/List;");
        let args = [JValue::Object(&intent), JValue::Int(0)];
        let found = env.call_method(&packages, jni_str!("queryIntentActivities"), sig, &args)?.l()?;
        let count = env.call_method(&found, jni_str!("size"), jni_sig!("()I"), &[])?.i()?;
        let mut packages_here = BTreeSet::new();
        for i in 0..count {
            // Its own frame: a phone's hundreds of apps would fill Java's table.
            let (package, app) = env.with_local_frame(16, |env| one(env, &packages, &found, i))?;
            if !taken.contains(&package) {
                packages_here.insert(package);
                apps.push(app);
            }
        }
        taken.append(&mut packages_here);
    }
    Ok(apps)
}

/// Entry `i` of the list: its package, and the app as the app library has it.
fn one(env: &mut Env, packages: &JObject, found: &JObject, i: i32) -> jni::errors::Result<(String, InstalledApp)> {
    let entry = env.call_method(found, jni_str!("get"), jni_sig!("(I)Ljava/lang/Object;"), &[JValue::Int(i)])?.l()?;
    let sig = jni_sig!("Landroid/content/pm/ActivityInfo;");
    let activity = env.get_field(&entry, jni_str!("activityInfo"), sig)?.l()?;
    let package = env.get_field(&activity, jni_str!("packageName"), jni_sig!("Ljava/lang/String;"))?.l()?;
    let package = text(env, &package)?;
    let class = env.get_field(&activity, jni_str!("name"), jni_sig!("Ljava/lang/String;"))?.l()?;
    let class = text(env, &class)?;
    let sig = jni_sig!("(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;");
    let name = env.call_method(&entry, jni_str!("loadLabel"), sig, &[JValue::Object(packages)])?.l()?;
    let name = text(env, &name)?;
    let app = InstalledApp { name, kind: InstalledKind::StoreApp, target: format!("{package}!{class}") };
    Ok((package, app))
}

fn intent<'l>(env: &mut Env<'l>, category: &str) -> jni::errors::Result<JObject<'l>> {
    let action = env.new_string(MAIN)?;
    let category = env.new_string(category)?;
    let class = jni_str!("android/content/Intent");
    let intent = env.new_object(class, jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&action)])?;
    let sig = jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;");
    env.call_method(&intent, jni_str!("addCategory"), sig, &[JValue::Object(&category)])?;
    Ok(intent)
}

/// Opens `package!activity`. An update may have renamed the screen, so what
/// Android names as the app's own start is tried after it.
pub fn start(id: &str) -> Result<(), String> {
    let (package, activity) = split_id(id)?;
    let named = java(|env, context| {
        let intent = intent(env, CATEGORIES[1])?;
        let app = component(env, package, activity)?;
        let sig = jni_sig!("(Landroid/content/ComponentName;)Landroid/content/Intent;");
        env.call_method(&intent, jni_str!("setComponent"), sig, &[JValue::Object(&app)])?;
        open(env, context, &intent)
    });
    if named.is_ok() {
        return Ok(());
    }
    let opened = java(|env, context| {
        let packages = package_manager(env, context)?;
        let package = env.new_string(package)?;
        let sig = jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;");
        let args = [JValue::Object(&package)];
        let mut intent = env.call_method(&packages, jni_str!("getLeanbackLaunchIntentForPackage"), sig, &args)?.l()?;
        if intent.is_null() {
            let sig = jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;");
            intent = env.call_method(&packages, jni_str!("getLaunchIntentForPackage"), sig, &args)?.l()?;
        }
        if intent.is_null() {
            return Ok(false);
        }
        open(env, context, &intent).map(|()| true)
    });
    match opened {
        Ok(true) => Ok(()),
        _ => Err("it is no longer on this TV, or does not open from other apps".into()),
    }
}

fn open(env: &mut Env, context: &JObject, intent: &JObject) -> jni::errors::Result<()> {
    let sig = jni_sig!("(I)Landroid/content/Intent;");
    env.call_method(intent, jni_str!("addFlags"), sig, &[JValue::Int(AS_HOME_SCREENS_DO)])?;
    let sig = jni_sig!("(Landroid/content/Intent;)V");
    env.call_method(context, jni_str!("startActivity"), sig, &[JValue::Object(intent)])?;
    Ok(())
}
