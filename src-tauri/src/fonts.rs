//! The font families installed on this machine, for the terminal font setting. Read
//! through DirectWrite's system font collection, which includes fonts installed for the
//! current user only, as Windows Terminal's font list does.

use serde::Serialize;

use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontFamily {
    /// The family's English name, which a CSS font stack matches.
    pub name: String,
    /// Whether DirectWrite marks one of the family's fonts as monospaced.
    pub monospace: bool,
}

/// The families sorted by name, case ignored, with a family listed more than once merged
/// into one that's monospace if any of them is.
pub fn sorted_families(families: Vec<FontFamily>) -> Vec<FontFamily> {
    let mut merged: Vec<FontFamily> = Vec::with_capacity(families.len());
    for family in families {
        if family.name.is_empty() {
            continue;
        }
        match merged.iter_mut().find(|f| f.name.eq_ignore_ascii_case(&family.name)) {
            Some(known) => known.monospace |= family.monospace,
            None => merged.push(family),
        }
    }
    merged.sort_by_key(|f| f.name.to_lowercase());
    merged
}

/// Async so the font scan runs off the main thread, which the window needs.
#[tauri::command]
pub async fn list_fonts() -> AppResult<Vec<FontFamily>> {
    Ok(sorted_families(installed()?))
}

#[cfg(windows)]
fn installed() -> AppResult<Vec<FontFamily>> {
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteFont1,
        IDWriteFontCollection,
    };
    use windows::core::{Interface, w};

    use crate::error::AppError;

    let failed = |e: windows::core::Error| AppError::Invalid(format!("couldn't list the installed fonts: {e}"));
    let mut families = Vec::new();
    // SAFETY: plain DirectWrite calls on interfaces it returns; each buffer passed in is
    // sized from the length DirectWrite reports for it.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(failed)?;
        let mut collection: Option<IDWriteFontCollection> = None;
        factory.GetSystemFontCollection(&mut collection, false).map_err(failed)?;
        let Some(collection) = collection else { return Ok(families) };
        for i in 0..collection.GetFontFamilyCount() {
            // A family DirectWrite can't read is left out rather than failing the list.
            let Ok(family) = collection.GetFontFamily(i) else { continue };
            let Ok(names) = family.GetFamilyNames() else { continue };
            let mut index = 0;
            let mut found = Default::default();
            if names.FindLocaleName(w!("en-us"), &mut index, &mut found).is_err() || !found.as_bool() {
                index = 0;
            }
            let Ok(len) = names.GetStringLength(index) else { continue };
            let mut name = vec![0u16; len as usize + 1];
            if names.GetString(index, &mut name).is_err() {
                continue;
            }
            let name = String::from_utf16_lossy(&name[..len as usize]);
            let monospace = (0..family.GetFontCount()).any(|j| {
                family
                    .GetFont(j)
                    .and_then(|font| font.cast::<IDWriteFont1>())
                    .is_ok_and(|font| font.IsMonospacedFont().as_bool())
            });
            families.push(FontFamily { name, monospace });
        }
    }
    Ok(families)
}

#[cfg(not(windows))]
fn installed() -> AppResult<Vec<FontFamily>> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn family(name: &str, monospace: bool) -> FontFamily {
        FontFamily { name: name.into(), monospace }
    }

    #[test]
    fn families_are_sorted_merged_and_named() {
        let families = sorted_families(vec![
            family("consolas", true),
            family("Arial", false),
            family("", true),
            family("Cascadia Mono", false),
            family("Cascadia Mono", true),
        ]);
        assert_eq!(
            families,
            vec![family("Arial", false), family("Cascadia Mono", true), family("consolas", true)]
        );
    }

    /// Every Windows install has Consolas, and DirectWrite marks it monospaced.
    #[cfg(windows)]
    #[test]
    fn lists_the_installed_fonts() {
        let families = sorted_families(installed().unwrap());
        assert!(families.contains(&family("Consolas", true)), "{families:?}");
    }
}
