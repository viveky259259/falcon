//! The app's Android package name and iOS bundle identifier, read from the
//! Flutter project.

use regex::Regex;
use std::collections::HashMap;
use std::path::Path;

/// The Android `applicationId` from `android/app/build.gradle(.kts)`
/// (`defaultConfig`, the first one in the file), else the `package`
/// attribute of `android/app/src/main/AndroidManifest.xml`.
pub fn android_package(project: &Path) -> Result<String, String> {
    let app = project.join("android").join("app");
    for name in ["build.gradle.kts", "build.gradle"] {
        if let Ok(text) = std::fs::read_to_string(app.join(name)) {
            if let Some(id) = application_id(&text) {
                return Ok(id);
            }
        }
    }
    let manifest = app.join("src").join("main").join("AndroidManifest.xml");
    if let Ok(text) = std::fs::read_to_string(&manifest) {
        if let Some(id) = manifest_package(&text) {
            return Ok(id);
        }
    }
    Err(format!(
        "Could not find the Android applicationId in {}/build.gradle(.kts) or AndroidManifest.xml",
        app.display()
    ))
}

/// `applicationId = "com.example.app"` or `applicationId "com.example.app"`,
/// skipping commented-out lines.
pub fn application_id(gradle: &str) -> Option<String> {
    let re = Regex::new(r#"^\s*applicationId\s*=?\s*["']([^"'$]+)["']"#).ok()?;
    gradle
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .find_map(|l| re.captures(l).map(|c| c[1].to_string()))
}

fn manifest_package(manifest: &str) -> Option<String> {
    let re = Regex::new(r#"<manifest[^>]*\spackage\s*=\s*"([^"]+)""#).ok()?;
    re.captures(manifest).map(|c| c[1].to_string())
}

/// The app's `PRODUCT_BUNDLE_IDENTIFIER` from
/// `ios/Runner.xcodeproj/project.pbxproj`.
pub fn ios_bundle_id(project: &Path) -> Result<String, String> {
    let pbxproj = project
        .join("ios")
        .join("Runner.xcodeproj")
        .join("project.pbxproj");
    let text = std::fs::read_to_string(&pbxproj)
        .map_err(|e| format!("Could not read {}: {e}", pbxproj.display()))?;
    bundle_id(&text).map_err(|e| format!("{e} in {}", pbxproj.display()))
}

/// The most common `PRODUCT_BUNDLE_IDENTIFIER` that is not a test target's
/// (Runner's Debug, Release and Profile configurations share it; the
/// RunnerTests target uses `<id>.RunnerTests`). Ties go to the first seen.
pub fn bundle_id(pbxproj: &str) -> Result<String, String> {
    let re = Regex::new(r#"PRODUCT_BUNDLE_IDENTIFIER\s*=\s*"?([^";]+)"?\s*;"#)
        .map_err(|e| e.to_string())?;
    let mut counts: HashMap<String, (usize, usize)> = HashMap::new();
    for (order, caps) in re.captures_iter(pbxproj).enumerate() {
        let id = caps[1].trim().to_string();
        if id.contains("Tests") {
            continue;
        }
        counts.entry(id).or_insert((0, order)).0 += 1;
    }
    let (id, _) = counts
        .into_iter()
        .max_by(|a, b| a.1 .0.cmp(&b.1 .0).then(b.1 .1.cmp(&a.1 .1)))
        .ok_or("No PRODUCT_BUNDLE_IDENTIFIER found")?;
    if id.contains("$(") || id.contains("${") {
        return Err(format!(
            "PRODUCT_BUNDLE_IDENTIFIER is `{id}`, which uses a build setting Falcon cannot resolve"
        ));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_application_id_from_groovy_and_kotlin_gradle() {
        let groovy = "android {\n    defaultConfig {\n        // applicationId \"old.id\"\n        applicationId \"com.example.groovy\"\n    }\n}";
        assert_eq!(
            application_id(groovy).as_deref(),
            Some("com.example.groovy")
        );
        let kts = "android {\n    namespace = \"com.example.ns\"\n    defaultConfig {\n        applicationId = \"com.example.kts\"\n        minSdk = flutter.minSdkVersion\n    }\n}";
        assert_eq!(application_id(kts).as_deref(), Some("com.example.kts"));
        assert_eq!(application_id("applicationId = \"$base.app\""), None);
        assert_eq!(application_id("namespace = \"a.b\""), None);
    }

    #[test]
    fn android_package_falls_back_to_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("android/app/src/main");
        std::fs::create_dir_all(&main).unwrap();
        std::fs::write(
            main.join("AndroidManifest.xml"),
            "<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\"\n    package=\"com.example.legacy\">\n</manifest>",
        )
        .unwrap();
        assert_eq!(android_package(dir.path()).unwrap(), "com.example.legacy");
        std::fs::write(
            dir.path().join("android/app/build.gradle.kts"),
            "android { defaultConfig {\n applicationId = \"com.example.kts\"\n } }",
        )
        .unwrap();
        assert_eq!(android_package(dir.path()).unwrap(), "com.example.kts");
        let empty = tempfile::tempdir().unwrap();
        assert!(android_package(empty.path())
            .unwrap_err()
            .contains("applicationId"));
    }

    #[test]
    fn picks_the_runner_bundle_id_not_the_tests() {
        let pbx = r#"
            PRODUCT_BUNDLE_IDENTIFIER = com.example.capture.RunnerTests;
            PRODUCT_BUNDLE_IDENTIFIER = com.example.capture;
            PRODUCT_BUNDLE_IDENTIFIER = com.example.capture.RunnerTests;
            PRODUCT_BUNDLE_IDENTIFIER = com.example.capture;
            PRODUCT_BUNDLE_IDENTIFIER = com.example.capture.RunnerTests;
            PRODUCT_BUNDLE_IDENTIFIER = com.example.capture;
        "#;
        assert_eq!(bundle_id(pbx).unwrap(), "com.example.capture");
        assert_eq!(
            bundle_id("PRODUCT_BUNDLE_IDENTIFIER = \"com.example.quoted\";").unwrap(),
            "com.example.quoted"
        );
        assert!(bundle_id("nothing here").is_err());
        let var = bundle_id("PRODUCT_BUNDLE_IDENTIFIER = \"$(BASE_ID).app\";").unwrap_err();
        assert!(var.contains("cannot resolve"), "{var}");
    }

    #[test]
    fn ios_bundle_id_reads_the_project_file() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("ios/Runner.xcodeproj");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(
            proj.join("project.pbxproj"),
            "PRODUCT_BUNDLE_IDENTIFIER = com.example.app;\n",
        )
        .unwrap();
        assert_eq!(ios_bundle_id(dir.path()).unwrap(), "com.example.app");
        let empty = tempfile::tempdir().unwrap();
        assert!(ios_bundle_id(empty.path()).is_err());
    }
}
