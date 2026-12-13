//! Catatan, to-do + pengingat, dan pengeluaran. Disimpan di ~/.zero/assistant.json.
use anyhow::{anyhow, bail, Context, Result};
use chrono::{Local, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::Path, sync::Mutex};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    next_id: u64,
    notes: Vec<Note>,
    tasks: Vec<Task>,
    expenses: Vec<Expense>,
}

#[derive(Serialize, Deserialize)]
struct Note {
    id: u64,
    text: String,
    created: String,
}

#[derive(Serialize, Deserialize)]
struct Task {
    id: u64,
    text: String,
    due: Option<String>,
    done: bool,
    notified: bool,
}

#[derive(Serialize, Deserialize)]
struct Expense {
    date: String,
    amount: f64,
    category: String,
    note: String,
}

static LOCK: Mutex<()> = Mutex::new(());

fn load(home: &Path) -> Result<Data> {
    match fs::read(home.join("assistant.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).context("assistant.json rusak, tidak ditimpa"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Data::default()),
        Err(e) => Err(e.into()),
    }
}

fn update<T>(home: &Path, f: impl FnOnce(&mut Data) -> Result<T>) -> Result<T> {
    let _guard = LOCK.lock().map_err(|_| anyhow!("lock"))?;
    let mut data = load(home)?;
    let out = f(&mut data)?;
    fs::create_dir_all(home)?;
    let tmp = home.join("assistant.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(&data)?)?;
    fs::rename(tmp, home.join("assistant.json"))?;
    Ok(out)
}

fn parse_due(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M")
        .ok()
        .or_else(|| {
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()?
                .and_hms_opt(9, 0, 0)
        })
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow!("'{key}' wajib"))
}

fn now() -> String {
    Local::now().format("%Y-%m-%d %H:%M").to_string()
}

pub fn run(home: &Path, name: &str, args: &Value) -> Result<String> {
    match name {
        "note_add" => update(home, |d| {
            d.next_id += 1;
            d.notes.push(Note {
                id: d.next_id,
                text: text(args, "text")?.into(),
                created: now(),
            });
            Ok(format!("catatan #{} disimpan", d.next_id))
        }),
        "note_search" => {
            let q = args["query"].as_str().unwrap_or("").to_lowercase();
            let hits: Vec<String> = load(home)?
                .notes
                .iter()
                .rev()
                .filter(|n| n.text.to_lowercase().contains(&q))
                .take(30)
                .map(|n| format!("#{} [{}] {}", n.id, n.created, n.text))
                .collect();
            Ok(if hits.is_empty() {
                "tidak ada catatan".into()
            } else {
                hits.join("\n")
            })
        }
        "task_add" => {
            let due = args["due"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from);
            if due.as_deref().is_some_and(|d| parse_due(d).is_none()) {
                bail!("due harus YYYY-MM-DD atau YYYY-MM-DD HH:MM");
            }
            update(home, |d| {
                d.next_id += 1;
                let task = Task {
                    id: d.next_id,
                    text: text(args, "text")?.into(),
                    due,
                    done: false,
                    notified: false,
                };
                d.tasks.push(task);
                Ok(format!("tugas #{} ditambahkan", d.next_id))
            })
        }
        "task_list" => tasks(home, args["all"].as_bool().unwrap_or(false)),
        "task_done" => update(home, |d| {
            let id = args["id"].as_u64().ok_or_else(|| anyhow!("'id' wajib"))?;
            let task = d
                .tasks
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or_else(|| anyhow!("tugas #{id} tidak ada"))?;
            task.done = true;
            Ok(format!("selesai: {}", task.text))
        }),
        "expense_add" => {
            let amount = args["amount"]
                .as_f64()
                .filter(|a| a.is_finite() && *a > 0.0);
            let amount = amount.ok_or_else(|| anyhow!("'amount' harus angka lebih dari 0"))?;
            let date = args["date"].as_str().map(String::from);
            let date = date.unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());
            if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
                bail!("date harus YYYY-MM-DD");
            }
            let category = text(args, "category")?.to_lowercase();
            update(home, |d| {
                let note = args["note"].as_str().unwrap_or("").to_string();
                d.expenses.push(Expense {
                    date: date.clone(),
                    amount,
                    category: category.clone(),
                    note,
                });
                Ok(format!("tercatat: {amount} untuk {category} ({date})"))
            })
        }
        "expense_summary" => {
            let month = args["month"].as_str().map(String::from);
            let month = month.unwrap_or_else(|| Local::now().format("%Y-%m").to_string());
            let data = load(home)?;
            let mut by_category = std::collections::BTreeMap::<&str, f64>::new();
            let mut lines = Vec::new();
            for e in data.expenses.iter().filter(|e| e.date.starts_with(&month)) {
                *by_category.entry(&e.category).or_default() += e.amount;
                lines.push(format!("{} {} {} {}", e.date, e.amount, e.category, e.note));
            }
            if lines.is_empty() {
                return Ok(format!("tidak ada pengeluaran di {month}"));
            }
            let total: f64 = by_category.values().sum();
            let summary: Vec<String> = by_category
                .iter()
                .map(|(c, v)| format!("{c}: {v}"))
                .collect();
            let recent: Vec<String> = lines.into_iter().rev().take(20).collect();
            Ok(format!(
                "{month} total {total}\n{}\n\nterbaru:\n{}",
                summary.join("\n"),
                recent.join("\n")
            ))
        }
        _ => bail!("tool tidak dikenal: {name}"),
    }
}

pub fn tasks(home: &Path, all: bool) -> Result<String> {
    let lines: Vec<String> = load(home)?
        .tasks
        .iter()
        .filter(|t| all || !t.done)
        .map(|t| {
            let mark = if t.done { "x" } else { " " };
            let due = t
                .due
                .as_ref()
                .map_or(String::new(), |d| format!(" (tenggat {d})"));
            format!("[{mark}] #{} {}{due}", t.id, t.text)
        })
        .collect();
    Ok(if lines.is_empty() {
        "tidak ada tugas".into()
    } else {
        lines.join("\n")
    })
}

/// Pengingat yang sudah jatuh tempo; masing-masing hanya sekali.
pub fn due_reminders(home: &Path) -> Vec<String> {
    let now = Local::now().naive_local();
    let ready = |t: &Task| {
        !t.done
            && !t.notified
            && t.due
                .as_deref()
                .and_then(parse_due)
                .is_some_and(|d| d <= now)
    };
    // Hanya menulis kalau memang ada yang jatuh tempo.
    if !load(home).is_ok_and(|d| d.tasks.iter().any(ready)) {
        return vec![];
    }
    update(home, |d| {
        let mut out = Vec::new();
        for t in d.tasks.iter_mut() {
            if ready(t) {
                t.notified = true;
                out.push(format!("PENGINGAT #{}: {}", t.id, t.text));
            }
        }
        Ok(out)
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reminder_fires_once_and_expenses_sum() {
        let home = std::env::temp_dir().join(format!("zero-asst-{}", crate::session::now_ms()));
        run(
            &home,
            "task_add",
            &json!({"text": "bayar", "due": "2020-01-01"}),
        )
        .unwrap();
        assert_eq!(due_reminders(&home).len(), 1);
        assert!(due_reminders(&home).is_empty());
        run(
            &home,
            "expense_add",
            &json!({"amount": 10000, "category": "Makan", "date": "2020-01-02"}),
        )
        .unwrap();
        run(
            &home,
            "expense_add",
            &json!({"amount": 5000, "category": "makan", "date": "2020-01-03"}),
        )
        .unwrap();
        let s = run(&home, "expense_summary", &json!({"month": "2020-01"})).unwrap();
        assert!(s.contains("total 15000"));
    }
}
