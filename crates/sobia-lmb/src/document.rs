use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table};

/// A strict-TOML document that can be changed without rewriting unrelated text.
///
/// LMB also accepts a more forgiving legacy syntax. Those files are parsed for
/// display with LMB's parser, but edits stay disabled until a strict document
/// can be parsed so Sobia never normalizes or loses the user's formatting.
#[derive(Debug)]
pub(crate) struct EditableDocument {
    document: DocumentMut,
    bom: bool,
    crlf: bool,
}

#[derive(Debug)]
pub(crate) enum EditError {
    MissingSection(String),
    NotATable(String),
    NotAValue(String),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingSection(section) => {
                write!(formatter, "Sobia could not create the '{section}' table")
            }
            Self::NotATable(section) => write!(formatter, "'{section}' is not a table"),
            Self::NotAValue(key) => write!(formatter, "'{key}' is not a scalar setting"),
        }
    }
}

impl EditableDocument {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let bom = text.starts_with('\u{feff}');
        let body = text.strip_prefix('\u{feff}').unwrap_or(text);
        let crlf = body.contains("\r\n");
        let without_pairs = body.replace("\r\n", "");
        if (crlf && without_pairs.contains('\n')) || without_pairs.contains('\r') {
            return Err(
                "mixed CRLF and LF line endings (or lone carriage returns) cannot be rewritten without changing formatting"
                    .into(),
            );
        }
        let normalized = body.replace("\r\n", "\n");
        let document = normalized
            .parse::<DocumentMut>()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            document,
            bom,
            crlf,
        })
    }

    #[cfg(test)]
    pub(crate) fn contains_table(&self, section: &str) -> bool {
        self.document
            .as_table()
            .get(section)
            .and_then(Item::as_table)
            .is_some()
    }

    /// List the existing keys in a standard table without changing its decor.
    pub(crate) fn section_keys(&self, section: &str) -> Result<Vec<String>, EditError> {
        let Some(item) = self.document.as_table().get(section) else {
            return Ok(Vec::new());
        };
        let table = item
            .as_table()
            .ok_or_else(|| EditError::NotATable(section.into()))?;
        Ok(table.iter().map(|(key, _)| key.to_owned()).collect())
    }

    /// Set (or create) `[section] key = value` while retaining unrelated decor.
    pub(crate) fn set(&mut self, section: &str, key: &str, value: &Value) -> Result<(), EditError> {
        let root = self.document.as_table_mut();
        if !root.contains_key(section) {
            root.insert(section, Item::Table(Table::new()));
        }
        let item = root
            .get_mut(section)
            .ok_or_else(|| EditError::MissingSection(section.into()))?;
        let table = item
            .as_table_mut()
            .ok_or_else(|| EditError::NotATable(section.into()))?;
        let mut replacement = json_to_item(value);
        // Replacing a value must not discard its inline comment or surrounding
        // spacing. Those live in the old value's decor in toml_edit.
        if let Some(existing) = table.get(key) {
            let existing_value = existing
                .as_value()
                .ok_or_else(|| EditError::NotAValue(key.into()))?;
            let replacement_value = replacement
                .as_value_mut()
                .ok_or_else(|| EditError::NotAValue(key.into()))?;
            *replacement_value.decor_mut() = existing_value.decor().clone();
        }
        table.insert(key, replacement);
        Ok(())
    }

    /// Remove a single key. An existing table header can remain; it is harmless.
    pub(crate) fn remove(&mut self, section: &str, key: &str) -> Result<bool, EditError> {
        let Some(table) = self
            .document
            .as_table_mut()
            .get_mut(section)
            .map(|item| {
                item.as_table_mut()
                    .ok_or_else(|| EditError::NotATable(section.into()))
            })
            .transpose()?
        else {
            return Ok(false);
        };
        Ok(table.remove(key).is_some())
    }

    /// Merge differently-cased spellings under one canonical key. LMB matches
    /// environment-variable names case-insensitively, so a saved lowercase
    /// spelling is still the same effective override as its uppercase form.
    pub(crate) fn canonicalize_key(
        &mut self,
        section: &str,
        canonical: &str,
    ) -> Result<(), EditError> {
        let Some(item) = self.document.as_table_mut().get_mut(section) else {
            return Ok(());
        };
        let table = item
            .as_table_mut()
            .ok_or_else(|| EditError::NotATable(section.into()))?;
        let matches = |key: &str| key.trim().eq_ignore_ascii_case(canonical);
        if !table.contains_key(canonical) {
            let winner = table
                .iter()
                .filter(|(key, _)| matches(key))
                .map(|(key, _)| key.to_owned())
                .last();
            if let Some(winner) = winner {
                let entry = table.remove(&winner).expect("chosen key exists");
                if !matches!(entry, Item::Value(_)) {
                    table.insert(&winner, entry);
                    return Err(EditError::NotAValue(canonical.into()));
                }
                table.insert(canonical, entry);
            }
        } else if !matches!(table.get(canonical), Some(Item::Value(_))) {
            return Err(EditError::NotAValue(canonical.into()));
        }
        let variants: Vec<String> = table
            .iter()
            .filter_map(|(key, item)| {
                if key != canonical && matches(key) && matches!(item, Item::Value(_)) {
                    Some(key.to_owned())
                } else {
                    None
                }
            })
            .collect();
        for variant in variants {
            table.remove(&variant);
        }
        Ok(())
    }

    /// Remove every differently-cased spelling of a key. Used when the last
    /// override is removed; a canonical spelling, if present, is also removed.
    pub(crate) fn remove_key_ignoring_case(
        &mut self,
        section: &str,
        key: &str,
    ) -> Result<bool, EditError> {
        let Some(item) = self.document.as_table_mut().get_mut(section) else {
            return Ok(false);
        };
        let table = item
            .as_table_mut()
            .ok_or_else(|| EditError::NotATable(section.into()))?;
        let keys: Vec<String> = table
            .iter()
            .filter(|(candidate, _)| candidate.trim().eq_ignore_ascii_case(key))
            .map(|(candidate, _)| candidate.to_owned())
            .collect();
        let mut removed = false;
        for candidate in keys {
            if let Some(Item::Value(_)) = table.get(&candidate) {
                table.remove(&candidate);
                removed = true;
            }
        }
        Ok(removed)
    }

    pub(crate) fn render(&self) -> String {
        let normalized = self.document.to_string().replace("\r\n", "\n");
        let mut rendered = if self.crlf {
            normalized.replace('\n', "\r\n")
        } else {
            normalized
        };
        if self.bom {
            rendered.insert(0, '\u{feff}');
        }
        rendered
    }
}

fn json_to_item(value: &Value) -> Item {
    match value {
        Value::Bool(value) => toml_edit::value(*value),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                toml_edit::value(value)
            } else if let Some(value) = number.as_u64() {
                let signed = i64::try_from(value).unwrap_or(i64::MAX);
                toml_edit::value(signed)
            } else {
                toml_edit::value(number.as_f64().unwrap_or_default())
            }
        }
        Value::String(value) => toml_edit::value(value.as_str()),
        _ => Item::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_comments_order_unknown_keys_and_crlf() {
        let source = "# hand comment\r\n[display]\r\nhdr = true # inline\r\n\r\n[future]\r\nkeep = 'yes'\r\n";
        let mut document = EditableDocument::parse(source).unwrap();
        document.set("display", "hdr", &Value::Bool(false)).unwrap();
        let rendered = document.render();
        assert!(rendered.contains("# hand comment\r\n"));
        assert!(rendered.contains("hdr = false # inline\r\n"));
        assert!(rendered.contains("[future]\r\nkeep = 'yes'\r\n"));
        assert!(!rendered.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn preserves_a_utf8_bom() {
        let mut document = EditableDocument::parse("\u{feff}[display]\nhdr = true\n").unwrap();
        document
            .set("display", "hdr_peak_nits", &Value::from(1500))
            .unwrap();
        assert!(document.render().starts_with('\u{feff}'));
    }

    #[test]
    fn adds_a_missing_table_and_removes_only_the_requested_key() {
        let mut document = EditableDocument::parse("[display]\nhdr = true\n").unwrap();
        document
            .set("overrides", "LARP_HDR_PAPER_WHITE", &Value::from("120"))
            .unwrap();
        assert!(document.contains_table("overrides"));
        assert!(!document.remove("display", "missing").unwrap());
        assert!(document.remove("display", "hdr").unwrap());
        let rendered = document.render();
        assert!(rendered.contains("[overrides]"));
        assert!(!rendered.contains("hdr = true"));
    }

    #[test]
    fn refuses_non_table_section_instead_of_rebuilding_it() {
        let mut document = EditableDocument::parse("display = 1\n").unwrap();
        let error = document
            .set("display", "hdr", &Value::Bool(true))
            .unwrap_err();
        assert_eq!(error.to_string(), "'display' is not a table");
    }
}
