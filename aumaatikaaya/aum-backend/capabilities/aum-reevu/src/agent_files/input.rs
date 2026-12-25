use serde_json::{Value, json};
use std::collections::BTreeSet;

const MAX_CELLS: usize = 150_000;
const MAX_ROWS: usize = 10_001; // includes header
const MAX_COLUMNS: usize = 128;
const MAX_TEXT: usize = 2 * 1024 * 1024;

pub(super) struct File<'a> {
    id: &'a str,
    name: &'a str,
    text: Option<&'a str>,
    sheets: Option<&'a Vec<Value>>,
    truncated: bool,
}

impl<'a> File<'a> {
    pub fn resolve(context: &'a Value, selector: Option<&str>) -> Result<Self, String> {
        let entries = context["attached_context"]
            .as_array()
            .ok_or("No files attached")?;
        let mut matches = entries.iter().filter(|v| {
            v["kind"] == "uploaded_file"
                && selector.is_none_or(|key| {
                    v["entity_id"] == key || v["label"] == key || v["metadata"]["file_name"] == key
                })
        });
        let item = matches.next().ok_or("Attachment not found")?;
        if matches.next().is_some() {
            return Err("Supply a unique file_id".into());
        }
        let meta = &item["metadata"];
        let id = item["entity_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 512)
            .ok_or("Missing or invalid attachment id")?;
        let name = meta["file_name"]
            .as_str()
            .or_else(|| item["label"].as_str())
            .filter(|s| !s.is_empty() && s.len() <= 512)
            .ok_or("Missing or invalid filename")?;
        let mut candidates = context["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["id"] == id);
        let full = candidates.next();
        if candidates.next().is_some() {
            return Err("Ambiguous file data".into());
        }
        let sheets = full.and_then(|v| v["sheets"].as_array());
        let text = if let Some(data) = full {
            data["text"].as_str()
        } else {
            meta["content_preview"].as_str()
        };
        if text.is_some_and(|s| s.len() > MAX_TEXT) || (text.is_some() && sheets.is_some()) {
            return Err("Invalid or oversized attachment body".into());
        }
        let truncated = match full {
            Some(data) => data["truncated"].as_bool().unwrap_or(true),
            None => meta["preview_truncated"].as_bool().unwrap_or(true),
        };
        Ok(Self {
            id,
            name,
            text,
            sheets,
            truncated,
        })
    }

    pub fn inspect(&self) -> Result<Value, String> {
        let mut sheets = vec![];
        if let Some(items) = self.sheets {
            if items.is_empty() || items.len() > 12 {
                return Err("Expected 1 to 12 sheets".into());
            }
            let mut cells = 0;
            let mut names = BTreeSet::new();
            for item in items {
                let name = item["name"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 512)
                    .ok_or("Missing or invalid sheet name")?;
                if !names.insert(name) {
                    return Err("Duplicate sheet name".into());
                }
                let rows = item["rows"].as_array().ok_or("Missing sheet rows")?;
                if rows.len() > MAX_ROWS {
                    return Err("Too many worksheet rows".into());
                }
                let mut width = 0;
                for row in rows {
                    let values = row.as_array().ok_or("Malformed row")?;
                    width = width.max(values.len());
                    cells += values.len();
                    if width > MAX_COLUMNS || cells > MAX_CELLS || !values.iter().all(valid_cell) {
                        return Err("Invalid or oversized worksheet data".into());
                    }
                }
                sheets.push(json!({"name":name,"rows":rows.len(),"columns":width}));
            }
        }
        Ok(
            json!({"file_id":self.id,"source":self.name,"authority":"user_attachment","truncated":self.truncated,
            "sheets":sheets,"characters":self.text.map(|t| t.chars().count()),"metadata_only":self.sheets.is_none() && self.text.is_none()}),
        )
    }

    pub fn document(&self, args: &Value) -> Result<Value, String> {
        let body = self.text.ok_or("No extracted document text available")?;
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let limit = args["limit"].as_u64().unwrap_or(6000) as usize;
        let total = body.chars().count();
        if offset > total {
            return Err("Offset exceeds supplied text".into());
        }
        let text: String = body.chars().skip(offset).take(limit).collect();
        Ok(
            json!({"source":self.name,"file_id":self.id,"text":text,"offset":offset,"total_characters":total,
            "truncated":self.truncated || offset != 0 || offset + limit < total, "source_truncated":self.truncated}),
        )
    }

    pub fn is_document(&self) -> bool {
        self.text.is_some() && self.delimiter().is_none()
    }

    fn delimiter(&self) -> Option<u8> {
        match self.name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "csv" => Some(b','),
            "tsv" => Some(b'\t'),
            _ => None,
        }
    }

    pub fn table(&self, args: &Value) -> Result<Table, String> {
        self.inspect()?;
        let sheet = args["sheet"].as_str();
        let (source, mut rows) = if let Some(items) = self.sheets {
            let item = items
                .iter()
                .find(|item| sheet.is_none_or(|name| item["name"] == name))
                .ok_or("Sheet not found")?;
            let source = format!(
                "{} / {}",
                self.name,
                item["name"].as_str().ok_or("Missing sheet name")?
            );
            let rows = item["rows"]
                .as_array()
                .ok_or("Missing rows")?
                .iter()
                .map(|r| r.as_array().cloned().ok_or("Malformed row"))
                .collect::<Result<Vec<_>, _>>()?;
            (source, rows)
        } else {
            if sheet.is_some() {
                return Err("No worksheet with this name".into());
            }
            let delimiter = self
                .delimiter()
                .ok_or("Attach a CSV, TSV or a workbook with structured rows")?;
            let text = self.text.ok_or("Missing spreadsheet data")?;
            let mut reader = csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .has_headers(false)
                .from_reader(text.as_bytes());
            let mut rows = vec![];
            // A byte-limited CSV may end inside a numeric field or a quoted
            // multiline cell. Never interpret that last fragment as evidence.
            let mut records = reader.records().peekable();
            while let Some(record) = records.next() {
                if self.truncated && records.peek().is_none() {
                    break;
                }
                let record = record.map_err(|_| "Inconsistent delimited rows")?;
                let n = rows.len() + 1;
                if n > MAX_ROWS
                    || record.len() > MAX_COLUMNS
                    || n * record.len() > MAX_CELLS
                    || record.iter().any(|s| s.len() > 32767)
                {
                    return Err("Oversized delimited table".into());
                }
                rows.push(record.iter().map(Value::from).collect());
            }
            (self.name.to_string(), rows)
        };
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return Err("Empty spreadsheet".into());
        }
        let mut header = rows.remove(0);
        header.resize(width, Value::Null);
        let mut columns = vec![];
        for (index, cell) in header.iter().enumerate() {
            let value = cell_text(cell);
            let mut name = value.trim().to_string();
            if name.is_empty() || columns.contains(&name) {
                name = format!("Column {}", index + 1);
                while columns.contains(&name) {
                    name.push('_');
                }
            }
            // Bound column-key expansion for paginated row-object results.
            if name.len() > 512 {
                return Err("Column name exceeds 512 bytes".into());
            }
            columns.push(name);
        }
        Ok(Table {
            source,
            columns,
            rows,
            truncated: self.truncated,
        })
    }
}

fn valid_cell(value: &Value) -> bool {
    !value.is_object() && !value.is_array() && value.as_str().is_none_or(|s| s.len() <= 32767)
}

pub(super) fn cell_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        _ => v.to_string(),
    }
}

pub(super) struct Table {
    pub source: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    pub truncated: bool,
}

impl Table {
    pub fn objects(input: &Value, source: &str) -> Result<Self, String> {
        let objects = input
            .as_array()
            .or_else(|| input["rows"].as_array())
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(input));
        if objects.is_empty() || objects.len() >= MAX_ROWS {
            return Err("Expected 1 to 10000 rows".into());
        }
        let mut columns = vec![];
        for obj in objects {
            for (name, value) in obj.as_object().ok_or("Expected row objects")? {
                if !valid_cell(value) || name.trim().is_empty() || name.len() > 512 {
                    return Err("Expected flat named columns".into());
                }
                if !columns.contains(name) {
                    columns.push(name.clone());
                }
                if columns.len() > MAX_COLUMNS || columns.len() * objects.len() > MAX_CELLS {
                    return Err("Table too large".into());
                }
            }
        }
        if columns.is_empty() {
            return Err("No columns".into());
        }
        // The row objects may be serialized in sorted key order. Preserve the
        // worksheet header order when a page is passed to the next tool.
        if let Some(header) = input["columns"].as_array() {
            if header.len() != columns.len() {
                return Err("Header and row columns differ".into());
            }
            let mut remaining: BTreeSet<_> = columns.iter().map(String::as_str).collect();
            let ordered = header
                .iter()
                .map(|name| {
                    name.as_str()
                        .filter(|key| remaining.remove(key))
                        .map(str::to_owned)
                        .ok_or("Header and row columns differ")
                })
                .collect::<Result<Vec<_>, _>>()?;
            columns = ordered;
        }
        let rows = objects
            .iter()
            .map(|r| columns.iter().map(|k| r[k].clone()).collect())
            .collect();
        Ok(Self {
            source: input["source"].as_str().unwrap_or(source).into(),
            columns,
            rows,
            truncated: input["truncated"].as_bool().unwrap_or(false),
        })
    }

    pub fn values(values: &[Value]) -> Self {
        Self {
            source: "supplied values".into(),
            columns: vec!["value".into()],
            rows: values.iter().map(|v| vec![v.clone()]).collect(),
            truncated: false,
        }
    }

    pub fn page(&self, args: &Value) -> Result<Value, String> {
        let offset = args["offset"].as_u64().unwrap_or(0) as usize;
        let limit = args["limit"].as_u64().unwrap_or(20) as usize;
        if offset > self.rows.len() {
            return Err("Offset exceeds supplied rows".into());
        }
        let rows: Vec<Value> = self
            .rows
            .iter()
            .skip(offset)
            .take(limit)
            .map(|row| {
                self.columns
                    .iter()
                    .enumerate()
                    .map(|(i, k)| (k.clone(), row.get(i).cloned().unwrap_or(Value::Null)))
                    .collect()
            })
            .collect();
        Ok(
            json!({"source":self.source,"columns":self.columns,"offset":offset,"limit":limit,"total_rows":self.rows.len(),
            "truncated":self.truncated || offset != 0 || offset + rows.len() < self.rows.len(),"source_truncated":self.truncated,"rows":rows}),
        )
    }
}
