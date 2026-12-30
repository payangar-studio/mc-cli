//! What the CLI reads and writes straight in a Krita document (`.kra`): the
//! visible image of its last save, and reference images, placed to the right
//! of the canvas and stacked downwards.
//!
//! Krita's Python API has no call for reference images, and pasting one
//! scales it to the canvas and lays it over it. A `.kra` is a zip whose
//! `maindoc.xml` lists the references of its `referenceimages` layer, each
//! with its PNG under `reference_images/` and its position as a transform:
//!
//! ```xml
//! <layer nodetype="referenceimages">
//!   <referenceimage src="reference_images/0.png" width="16" height="16"
//!     transform="matrix(1,0,0,1,20,0)" keepAspectRatio="true" opacity="1" saturation="1"/>
//! </layer>
//! ```
//!
//! The document must not be open in Krita while it is rewritten.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{Context as _, Error, Result};

/// Pixels between the canvas and the references, and between references.
pub const GAP: u32 = 4;

const MAINDOC: &str = "maindoc.xml";
/// The visible image, which Krita writes on each save.
const MERGED: &str = "mergedimage.png";
const LAYER_OPEN: &str = r#"<layer nodetype="referenceimages">"#;
/// How the reference layer is found, whatever other attributes Krita gives it.
const LAYER_TYPE: &str = r#"nodetype="referenceimages""#;

/// Adds the PNGs `references` to the document at `kra`, right of its canvas,
/// below the references it already has.
pub fn add_references(kra: &Path, references: &[Vec<u8>]) -> Result<()> {
    if references.is_empty() {
        return Ok(());
    }
    let bytes = fs::read(kra).context(format!("reading {}", kra.display()))?;
    let mut zip =
        ZipArchive::new(Cursor::new(bytes)).context(format!("reading {}", kra.display()))?;
    let mut xml = String::new();
    zip.by_name(MAINDOC)
        .context(format!("reading {MAINDOC} of {}", kra.display()))?
        .read_to_string(&mut xml)
        .context(format!("reading {MAINDOC} of {}", kra.display()))?;

    let not_krita = || {
        Error::internal(
            format!(
                "{} is not a Krita document this CLI can read",
                kra.display()
            ),
            "open it in Krita and save it again, or remove it to start over",
        )
    };
    let width: u32 = attribute(&xml, "<IMAGE", "width")
        .and_then(|w| w.parse().ok())
        .ok_or_else(not_krita)?;
    let existing = xml.matches("<referenceimage ").count();
    // Existing references keep their place, whatever it is now; new ones go
    // below one 16-pixel slot per existing reference.
    let mut y = existing as u32 * (16 + GAP);
    let mut items = String::new();
    let mut files = Vec::new();
    for (i, png) in references.iter().enumerate() {
        let (w, h) = png_size(png).ok_or_else(|| {
            Error::usage(
                "a reference image is not a PNG",
                "pass vanilla textures, which are PNGs",
            )
        })?;
        let name = format!("reference_images/{}.png", existing + i);
        items.push_str(&format!(
            r#"<referenceimage height="{h}" keepAspectRatio="true" opacity="1" saturation="1" src="{name}" transform="matrix(1,0,0,1,{x},{y})" width="{w}"/>"#,
            x = width + GAP,
        ));
        files.push((name, png));
        y += h + GAP;
    }
    let xml = match xml.find(LAYER_TYPE) {
        Some(at) => {
            let end = xml[at..].find('>').ok_or_else(not_krita)? + at;
            if xml[..end].ends_with('/') {
                // An empty layer, written `<layer .../>`.
                format!("{}>{items}</layer>{}", &xml[..end - 1], &xml[end + 1..])
            } else {
                let close = xml[end..].find("</layer>").ok_or_else(not_krita)? + end;
                format!("{}{items}{}", &xml[..close], &xml[close..])
            }
        }
        None => {
            let layers = xml.find("<layers>").ok_or_else(not_krita)? + "<layers>".len();
            format!(
                "{}{LAYER_OPEN}{items}</layer>{}",
                &xml[..layers],
                &xml[layers..]
            )
        }
    };

    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    // `mimetype` stays first and stored, as Krita writes it.
    for i in 0..zip.len() {
        let file = zip
            .by_index_raw(i)
            .context(format!("reading {}", kra.display()))?;
        if file.name().ok().as_deref() != Some(MAINDOC) {
            out.raw_copy_file(file)
                .context(format!("writing {}", kra.display()))?;
        }
    }
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    out.start_file(MAINDOC, deflated)
        .context(format!("writing {}", kra.display()))?;
    out.write_all(xml.as_bytes())
        .context(format!("writing {}", kra.display()))?;
    for (name, png) in files {
        out.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .context(format!("writing {}", kra.display()))?;
        out.write_all(png)
            .context(format!("writing {}", kra.display()))?;
    }
    let bytes = out
        .finish()
        .context(format!("writing {}", kra.display()))?
        .into_inner();
    let mut tmp = kra.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, bytes).context(format!("writing {}", kra.display()))?;
    fs::rename(&tmp, kra).context(format!("writing {}", kra.display()))?;
    Ok(())
}

/// The visible image of the document at `kra` when it was last saved, a PNG.
pub fn merged_image(kra: &Path) -> Result<Vec<u8>> {
    let reading = || format!("reading {MERGED} of {}", kra.display());
    let file = fs::File::open(kra).context(reading())?;
    let mut zip = ZipArchive::new(file).context(reading())?;
    let mut png = Vec::new();
    zip.by_name(MERGED)
        .context(reading())?
        .read_to_end(&mut png)
        .context(reading())?;
    Ok(png)
}

/// The value of `name` in the first tag opening with `tag`.
fn attribute<'a>(xml: &'a str, tag: &str, name: &str) -> Option<&'a str> {
    let start = xml.find(tag)?;
    let end = xml[start..].find('>')? + start;
    let element = &xml[start..end];
    let key = format!(" {name}=\"");
    let at = element.find(&key)? + key.len();
    let len = element[at..].find('"')?;
    Some(&element[at..at + len])
}

/// The width and height of a PNG, read from its header.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 24 || &png[..8] != SIGNATURE || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The smallest valid PNG header of a `w`x`h` image.
    pub fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        out.extend(w.to_be_bytes());
        out.extend(h.to_be_bytes());
        out.extend([8, 6, 0, 0, 0]);
        out
    }

    fn kra(dir: &Path, xml: &str) -> std::path::PathBuf {
        let path = dir.join("t.kra");
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        out.start_file(
            "mimetype",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
        out.write_all(b"application/x-krita").unwrap();
        out.start_file(MAINDOC, SimpleFileOptions::default())
            .unwrap();
        out.write_all(xml.as_bytes()).unwrap();
        out.start_file("t/layers/layer1", SimpleFileOptions::default())
            .unwrap();
        out.write_all(b"pixels").unwrap();
        fs::write(&path, out.finish().unwrap().into_inner()).unwrap();
        path
    }

    fn read(path: &Path) -> (Vec<String>, String) {
        let mut zip = ZipArchive::new(Cursor::new(fs::read(path).unwrap())).unwrap();
        let names = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        let mut xml = String::new();
        zip.by_name(MAINDOC)
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        (names, xml)
    }

    const DOC: &str = r#"<DOC><IMAGE height="16" width="16" name="t"><layers><layer name="texture" nodetype="paintlayer"/></layers></IMAGE></DOC>"#;

    #[test]
    fn references_go_right_of_the_canvas_stacked_downwards() {
        let dir = tempfile::tempdir().unwrap();
        let path = kra(dir.path(), DOC);
        add_references(&path, &[png(16, 16), png(32, 8)]).unwrap();
        let (names, xml) = read(&path);
        assert_eq!(names[0], "mimetype");
        assert!(names.contains(&"t/layers/layer1".to_owned()));
        assert!(names.contains(&"reference_images/0.png".to_owned()));
        assert!(names.contains(&"reference_images/1.png".to_owned()));
        assert!(xml.contains(r#"<layers><layer nodetype="referenceimages"><referenceimage height="16" keepAspectRatio="true" opacity="1" saturation="1" src="reference_images/0.png" transform="matrix(1,0,0,1,20,0)" width="16"/><referenceimage height="8" keepAspectRatio="true" opacity="1" saturation="1" src="reference_images/1.png" transform="matrix(1,0,0,1,20,20)" width="32"/></layer><layer name="texture""#), "{xml}");
    }

    #[test]
    fn an_existing_reference_layer_gets_the_new_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = kra(dir.path(), DOC);
        add_references(&path, &[png(16, 16)]).unwrap();
        add_references(&path, &[png(16, 16)]).unwrap();
        let (names, xml) = read(&path);
        assert_eq!(xml.matches(LAYER_OPEN).count(), 1);
        assert!(
            xml.contains(r#"src="reference_images/1.png" transform="matrix(1,0,0,1,20,20)""#),
            "{xml}"
        );
        assert_eq!(
            names
                .iter()
                .filter(|n| n.starts_with("reference_images/"))
                .count(),
            2
        );
    }

    #[test]
    fn a_reference_layer_saved_by_krita_is_found_by_its_type() {
        let dir = tempfile::tempdir().unwrap();
        let path = kra(
            dir.path(),
            &DOC.replace(
                "<layers>",
                r#"<layers><layer name="refs" nodetype="referenceimages" visible="1"/>"#,
            ),
        );
        add_references(&path, &[png(16, 16)]).unwrap();
        let (_, xml) = read(&path);
        assert_eq!(xml.matches(LAYER_TYPE).count(), 1, "{xml}");
        assert!(
            xml.contains(
                r#"<layer name="refs" nodetype="referenceimages" visible="1"><referenceimage "#
            ),
            "{xml}"
        );
        assert!(
            xml.contains(r#"width="16"/></layer><layer name="texture""#),
            "{xml}"
        );
    }

    #[test]
    fn a_file_that_is_not_a_png_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = kra(dir.path(), DOC);
        let err = add_references(&path, &[b"nope".to_vec()]).unwrap_err();
        assert!(err.to_string().contains("not a PNG"), "{err}");
    }

    #[test]
    fn the_merged_image_is_read_and_its_absence_named() {
        let dir = tempfile::tempdir().unwrap();
        let path = kra(dir.path(), DOC);
        let err = merged_image(&path).unwrap_err();
        assert!(err.to_string().contains("mergedimage.png of"), "{err}");
        let mut out = ZipWriter::new_append(
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap(),
        )
        .unwrap();
        out.start_file(MERGED, SimpleFileOptions::default())
            .unwrap();
        out.write_all(b"png").unwrap();
        out.finish().unwrap();
        assert_eq!(merged_image(&path).unwrap(), b"png");
    }

    #[test]
    fn png_size_reads_the_header() {
        assert_eq!(png_size(&png(256, 128)), Some((256, 128)));
        assert_eq!(png_size(b"GIF89a"), None);
    }
}
