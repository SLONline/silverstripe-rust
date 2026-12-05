//! `Symfony\Component\DomCrawler\Field\FileFormField` – a file input: the value is the upload array (name,
//! type, tmp_name, error, size) of a copy of the given file

use html5::dom::{Dom, NodeId};

use super::form_field::{FieldValue, FormField, Kind, SetValue};

/// UPLOAD_ERR_* codes setErrorCode() accepts
const UPLOAD_ERRORS: [i64; 7] = [1, 2, 3, 4, 6, 7, 8];
const UPLOAD_ERR_OK: i64 = 0;
const UPLOAD_ERR_NO_FILE: i64 = 4;

fn upload(name: &str, tmp_name: &str, error: i64, size: u64) -> FieldValue {
    FieldValue::List(vec![
        ("name".into(), name.into()),
        ("type".into(), String::new()),
        ("tmp_name".into(), tmp_name.into()),
        ("error".into(), error.to_string()),
        ("size".into(), size.to_string()),
    ])
}

impl FormField {
    /// new FileFormField($node)
    pub fn file(dom: &Dom, node: NodeId) -> Result<FormField, String> {
        let tag = dom.tag_name(node).unwrap_or("");
        if tag != "input" {
            return Err(format!("A FileFormField can only be created from an input tag ({tag} given)."));
        }
        let r#type = dom.attr(node, "type").unwrap_or("");
        if !r#type.eq_ignore_ascii_case("file") {
            return Err(format!("A FileFormField can only be created from an input tag with a type of file (given type is \"{type}\")."));
        }
        let mut f = FormField { node, name: dom.attr(node, "name").unwrap_or("").to_string(), value: FieldValue::Null, kind: Kind::File };
        f.file_set_value(None);
        Ok(f)
    }

    /// setErrorCode($error)
    pub fn set_error_code(&mut self, error: i64) -> Result<(), String> {
        if !UPLOAD_ERRORS.contains(&error) {
            return Err(format!("The error code \"{error}\" is not valid."));
        }
        self.value = upload("", "", error, 0);
        Ok(())
    }

    /// upload($value)
    pub fn upload(&mut self, value: Option<&str>) {
        self.file_set_value(value);
    }

    /// FileFormField::setValue(): a readable file is copied to a temporary file
    pub(crate) fn file_set_value(&mut self, value: Option<&str>) {
        if let Some(path) = value.filter(|p| std::fs::File::open(p).is_ok()) {
            let p = std::path::Path::new(path);
            let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let mut tmp = std::env::temp_dir().join(format!("{name}{:06x}", std::process::id() ^ (size as u32)));
            if let Some(ext) = p.extension() {
                tmp.set_extension(ext);
            }
            let _ = std::fs::copy(p, &tmp);
            self.value = upload(&name, &tmp.to_string_lossy(), UPLOAD_ERR_OK, size);
        } else {
            self.value = upload("", "", UPLOAD_ERR_NO_FILE, 0);
        }
    }

    /// setFilePath($path)
    pub fn set_file_path(&mut self, path: &str) {
        self.base_set_value(SetValue::Str(path.to_string()));
    }
}
