//! Opening and saving files: dialogs on the desktop, uploads and downloads in the browser.

/// What a picked file is for.
#[derive(Clone, Copy)]
pub enum Use {
    Capture(sdscope::bits::Order),
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Dropped,
    Points,
}

pub type Outcome = Result<String, String>;

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::Outcome;
    use std::path::PathBuf;

    pub fn pick(title: &str, extensions: &[&str]) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Files", extensions).set_title(title).pick_file()
    }

    pub fn save(name: &str, data: &[u8]) -> Option<Outcome> {
        let f = rfd::FileDialog::new().set_file_name(name).save_file()?;
        Some(match std::fs::write(&f, data) {
            Ok(()) => Ok(format!("Saved {}", f.display())),
            Err(e) => Err(format!("Could not save: {e}")),
        })
    }

    /// Where an export goes.
    pub struct Target(PathBuf);

    pub fn target() -> Option<Target> {
        rfd::FileDialog::new().set_title("Folder for the figures and tables").pick_folder().map(Target)
    }

    impl Target {
        pub fn write(&self, files: &[(String, Vec<u8>)]) -> Outcome {
            sdscope::export::write(&self.0, files)?;
            Ok(format!("Saved {} files to {}", files.len(), self.0.display()))
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::Outcome;
    use wasm_bindgen::{JsCast, JsValue};

    fn download(name: &str, data: &[u8]) -> Result<(), JsValue> {
        let document = web_sys::window().and_then(|w| w.document()).ok_or("no page")?;
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(data));
        let blob = web_sys::Blob::new_with_u8_array_sequence(&parts)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let a: web_sys::HtmlAnchorElement = document.create_element("a")?.unchecked_into();
        a.set_href(&url);
        a.set_download(name);
        a.click();
        web_sys::Url::revoke_object_url(&url)
    }

    pub fn save(name: &str, data: &[u8]) -> Option<Outcome> {
        Some(match download(name, data) {
            Ok(()) => Ok(format!("Downloaded {name}")),
            Err(_) => Err(format!("The browser could not download {name}.")),
        })
    }

    /// The browser has no folders, so an export is one zip file.
    pub struct Target;

    pub fn target() -> Option<Target> {
        Some(Target)
    }

    impl Target {
        pub fn write(&self, files: &[(String, Vec<u8>)]) -> Outcome {
            let zip = sdscope::export::zip(files)?;
            save("sdscope_export.zip", &zip).unwrap_or_else(|| Err("Nothing was saved.".into()))
        }
    }
}

pub use imp::*;

/// The line shown below the display after saving.
pub fn message(r: Outcome) -> Option<(bool, String)> {
    Some(match r {
        Ok(m) => (true, m),
        Err(m) => (false, m),
    })
}
