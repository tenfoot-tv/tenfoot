//! The icon of a Linux menu entry (`.desktop`): what the .exe reader is on
//! Windows. An entry names a picture file, or an icon that lies in several
//! sizes in the icon folders; the best fit for a tile is taken.

use std::path::{Path, PathBuf};

use image::RgbaImage;

use super::picture;
use super::resolve::{ExeIcons, read_picture};
use crate::desktop_entry::{DesktopEntry, data_folders};

/// Best first: a drawing at any size, then the size of a tile, then larger
/// before smaller (a small picture blown up looks bad).
const SIZES: [&str; 9] =
    ["512x512", "scalable", "256x256", "1024x1024", "192x192", "128x128", "96x96", "64x64", "48x48"];

pub struct LinuxIcons;

impl ExeIcons for LinuxIcons {
    fn extract(&self, path: &Path) -> Result<RgbaImage, String> {
        let file = find(path, &data_folders(|v| std::env::var_os(v)))?;
        picture::decode(&read_picture(&file)?)
    }
}

fn find(path: &Path, data: &[PathBuf]) -> Result<PathBuf, String> {
    if !path.extension().is_some_and(|e| e == "desktop") {
        return Err(format!("{} carries no icon", path.display()));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{} could not be read ({e})", path.display()))?;
    let entry = DesktopEntry::parse(&text, &[]).ok_or_else(|| format!("{} is not an app", path.display()))?;
    let icon = entry.icon.ok_or_else(|| format!("{} names no icon", path.display()))?;
    if icon.starts_with('/') {
        return Ok(PathBuf::from(icon))
            .and_then(|p: PathBuf| p.is_file().then_some(p).ok_or("its icon is gone".into()));
    }
    // Old entries write the ending too.
    let name = [".png", ".svg", ".xpm"].iter().find_map(|e| icon.strip_suffix(e)).unwrap_or(&icon);
    if name.contains('/') {
        return Err(format!("{icon} is not an icon name"));
    }
    let themed = SIZES.iter().flat_map(|size| {
        data.iter().flat_map(move |d| {
            let folder = d.join("icons/hicolor").join(size).join("apps");
            ["svg", "png"].map(|end| folder.join(format!("{name}.{end}")))
        })
    });
    let loose = data.iter().flat_map(|d| ["svg", "png"].map(|end| d.join("pixmaps").join(format!("{name}.{end}"))));
    themed.chain(loose).find(|f| f.is_file()).ok_or_else(|| format!("no picture for the icon {icon}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_best_size_and_the_persons_own_first() {
        let root = std::env::temp_dir().join(format!("tenfoot-icons-{}", std::process::id()));
        let put = |path: &str, text: &str| {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        };
        let data = [root.join("own"), root.join("usr")];
        let entry = put("a.desktop", "[Desktop Entry]\nType=Application\nName=A\nExec=a\nIcon=a.png\n");
        assert!(find(&entry, &data).is_err());
        let loose = put("usr/pixmaps/a.png", "");
        assert_eq!(find(&entry, &data), Ok(loose));
        let small = put("usr/icons/hicolor/48x48/apps/a.png", "");
        assert_eq!(find(&entry, &data), Ok(small));
        let drawing = put("usr/icons/hicolor/scalable/apps/a.svg", "");
        assert_eq!(find(&entry, &data), Ok(drawing));
        let own = put("own/icons/hicolor/scalable/apps/a.svg", "");
        assert_eq!(find(&entry, &data), Ok(own));
        let whole = put("b.png", "");
        let text = format!("[Desktop Entry]\nType=Application\nName=B\nExec=b\nIcon={}\n", whole.display());
        assert_eq!(find(&put("b.desktop", &text), &data), Ok(whole));
        assert!(find(&put("c.desktop", "[Desktop Entry]\nName=C\nExec=c\nIcon=../../x\n"), &data).is_err());
        assert!(find(Path::new("/usr/bin/a"), &data).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
