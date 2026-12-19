//! Popup klarifikasi: satu atau beberapa pertanyaan, tiap pertanyaan punya opsi
//! sendiri dan satu kolom ketik bebas.

use super::markdown::{clean, wrap, wrap_with_prefix};
use super::{badge_style, hud_border, style, surface_style, Palette};
use crate::agent::{AskA, AskQ};
use crossterm::event::KeyCode;
use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
    Frame,
};
use tokio::sync::oneshot;

const MAX_TYPED: usize = 1000;

pub struct Question {
    pub qs: Vec<AskQ>,
    pub answers: Vec<AskA>,
    pub cur: usize,
    /// 0..options.len() = opsi; options.len() = kolom ketik.
    pub cursor: usize,
    pub reply: oneshot::Sender<Vec<AskA>>,
}

#[derive(Debug, PartialEq)]
pub enum Out {
    Stay,
    Submit,
    Skip,
}

impl Question {
    pub fn new(qs: Vec<AskQ>, reply: oneshot::Sender<Vec<AskA>>) -> Self {
        let answers = vec![AskA::default(); qs.len()];
        Self { qs, answers, cur: 0, cursor: 0, reply }
    }

    fn q(&self) -> &AskQ {
        &self.qs[self.cur]
    }

    fn on_custom(&self) -> bool {
        self.cursor == self.q().options.len()
    }

    fn rows(&self) -> usize {
        self.q().options.len() + 1
    }

    fn toggle(&mut self, i: usize) {
        let multi = self.q().multi;
        let a = &mut self.answers[self.cur];
        if let Some(pos) = a.picked.iter().position(|&p| p == i) {
            a.picked.remove(pos);
        } else {
            if !multi {
                a.picked.clear();
            }
            a.picked.push(i);
            a.picked.sort_unstable();
        }
    }

    fn go(&mut self, to: usize) {
        self.cur = to;
        self.cursor = 0;
    }

    fn type_char(&mut self, c: char) {
        let n = self.q().options.len();
        self.cursor = n;
        let a = &mut self.answers[self.cur];
        if a.text.chars().count() < MAX_TYPED {
            a.text.push(c);
        }
    }

    /// Enter: pilih yang disorot kalau belum ada jawaban, lalu lanjut atau kirim.
    fn advance(&mut self) -> Out {
        if self.answers[self.cur].is_empty() && !self.on_custom() {
            self.toggle(self.cursor);
        }
        if self.cur + 1 < self.qs.len() {
            self.go(self.cur + 1);
            Out::Stay
        } else {
            Out::Submit
        }
    }

    /// `more_coming` = tombol ini bagian dari paste: boleh mengetik, tapi tidak boleh memilih atau mengirim.
    pub fn key(&mut self, code: KeyCode, more_coming: bool) -> Out {
        match code {
            KeyCode::Esc => return Out::Skip,
            KeyCode::Up => self.cursor = self.cursor.checked_sub(1).unwrap_or(self.rows() - 1),
            KeyCode::Down => self.cursor = (self.cursor + 1) % self.rows(),
            KeyCode::Left if self.cur > 0 => self.go(self.cur - 1),
            KeyCode::Right | KeyCode::Tab if self.cur + 1 < self.qs.len() && !more_coming => self.go(self.cur + 1),
            KeyCode::Enter if !more_coming => return self.advance(),
            KeyCode::Backspace if self.on_custom() => {
                self.answers[self.cur].text.pop();
            }
            KeyCode::Char(' ') if !self.on_custom() && !more_coming => self.toggle(self.cursor),
            KeyCode::Char(c) => {
                let idx = c.to_digit(10).and_then(|n| (n as usize).checked_sub(1)).filter(|&i| i < self.q().options.len());
                match idx {
                    Some(i) if !self.on_custom() && !more_coming => {
                        self.cursor = i;
                        self.toggle(i);
                    }
                    _ => self.type_char(c),
                }
            }
            _ => {}
        }
        Out::Stay
    }

    pub fn into_answers(self) -> (Vec<AskQ>, Vec<AskA>, oneshot::Sender<Vec<AskA>>) {
        (self.qs, self.answers, self.reply)
    }

    pub fn pick_option(&mut self, i: usize) {
        if i < self.q().options.len() {
            self.cursor = i;
            self.toggle(i);
        }
    }

    pub fn focus_custom(&mut self) {
        self.cursor = self.q().options.len();
    }

    pub fn click_advance(&mut self) -> Out {
        self.advance()
    }
}

pub fn draw(f: &mut Frame, area: Rect, input: Rect, q: &Question, pal: &Palette) {
    let mut unused = Vec::new();
    draw_hits(f, area, input, q, pal, &mut unused);
}

pub(super) fn draw_hits(
    f: &mut Frame,
    area: Rect,
    input: Rect,
    q: &Question,
    pal: &Palette,
    hits: &mut Vec<super::HitBox>,
) {
    let width = input.width.max(24).min(area.width);
    let inner_w = width.saturating_sub(4).max(10) as usize;
    let cur = q.q();
    let ans = &q.answers[q.cur];

    // Kepala: penanda tiap soal (✓ terjawab, ● soal ini, ○ belum) dan teks pertanyaan.
    let mut head: Vec<Line<'static>> = Vec::new();
    if q.qs.len() > 1 {
        let marks: Vec<Span<'static>> = q
            .answers
            .iter()
            .enumerate()
            .flat_map(|(i, a)| {
                let (m, st) = if i == q.cur {
                    ("●", style(pal.accent).add_modifier(Modifier::BOLD))
                } else if !a.is_empty() {
                    ("✓", style(pal.ok))
                } else {
                    ("○", style(pal.muted))
                };
                [Span::styled(m, st), Span::raw(" ")]
            })
            .collect();
        head.push(Line::from(marks));
    }
    head.extend(wrap(
        vec![Span::styled(clean(&cur.question), style(pal.text).add_modifier(Modifier::BOLD))],
        inner_w,
    ));
    head.push(Line::default());

    // Baris opsi + kolom ketik; catat baris yang sedang disorot supaya tetap terlihat.
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut row_actions: Vec<super::ClickAction> = Vec::new();
    let mut active_line = 0;
    for (i, opt) in cur.options.iter().enumerate() {
        let active = q.cursor == i;
        let picked = ans.picked.contains(&i);
        let mark = match (cur.multi, picked) {
            (true, true) => "[x]",
            (true, false) => "[ ]",
            (false, true) => "(●)",
            (false, false) => "( )",
        };
        let pointer = if active { "▸" } else { " " };
        let st = if active {
            badge_style(pal.accent, pal)
        } else if picked {
            style(pal.ok).add_modifier(Modifier::BOLD)
        } else {
            style(pal.text)
        };
        let lines = wrap_with_prefix(
            vec![Span::styled(format!(" {pointer} {mark} {}. {}", i + 1, clean(opt)), st)],
            inner_w,
            "          ",
            st,
        );
        if active {
            active_line = rows.len() + lines.len() - 1;
        }
        for _ in 0..lines.len() {
            row_actions.push(super::ClickAction::ClarifyOption(i));
        }
        rows.extend(lines);
    }
    {
        let active = q.on_custom();
        let pointer = if active { "▸" } else { " " };
        let label_st = if active {
            style(pal.accent).add_modifier(Modifier::BOLD)
        } else {
            style(pal.muted)
        };
        let mut spans = vec![Span::styled(format!(" {pointer} ✎ ketik sendiri: "), label_st)];
        if ans.text.is_empty() {
            let hint = if active { "▏" } else { "(opsional)" };
            spans.push(Span::styled(hint, style(pal.muted)));
        } else {
            spans.push(Span::styled(clean(&ans.text), style(pal.text)));
            if active {
                spans.push(Span::styled("▏", style(pal.accent)));
            }
        }
        let lines = wrap_with_prefix(spans, inner_w, "     ", style(pal.text));
        if active {
            active_line = rows.len() + lines.len() - 1;
        }
        for _ in 0..lines.len() {
            row_actions.push(super::ClickAction::ClarifyCustom);
        }
        rows.extend(lines);
    }

    let max_h = input.y.saturating_sub(1);
    let height = ((head.len() + rows.len()) as u16 + 2).min(max_h).max(4);
    let visible = (height as usize).saturating_sub(2);
    let room = visible.saturating_sub(head.len()).max(1);
    let skip = (active_line + 1).saturating_sub(room).min(rows.len().saturating_sub(room));
    let head_len = head.len();
    let mut body = head;
    body.extend(rows.into_iter().skip(skip).take(room));

    let title = if q.qs.len() > 1 {
        format!(" // CLARIFY [{}/{}] ", q.cur + 1, q.qs.len())
    } else {
        " // CLARIFY ".to_string()
    };
    let last = q.cur + 1 == q.qs.len();
    let submit_txt = if last { " [Enter kirim] " } else { " [Enter lanjut] " };
    let skip_txt = " [Esc lewati] ";
    let hint = if q.qs.len() > 1 {
        format!(" ↑↓ pindah · Spasi pilih ·{submit_txt}· ←→ soal ·{skip_txt}")
    } else {
        format!(" ↑↓ pindah · Spasi/1-9 pilih ·{submit_txt}·{skip_txt}")
    };
    let pop = Rect { x: input.x, y: input.y.saturating_sub(height), width, height };
    for (vis_i, action) in row_actions.into_iter().skip(skip).take(room).enumerate() {
        let y = pop.y + 1 + (head_len + vis_i) as u16;
        if y < pop.y + pop.height.saturating_sub(1) {
            hits.push(super::HitBox {
                rect: Rect { x: pop.x + 1, y, width: pop.width.saturating_sub(2), height: 1 },
                action,
            });
        }
    }
    if let Some(sx) = hint.find(submit_txt) {
        let bx = pop.x + 1 + hint[..sx].chars().count() as u16;
        let bw = submit_txt.chars().count() as u16;
        hits.push(super::HitBox {
            rect: Rect { x: bx, y: pop.y + pop.height - 1, width: bw, height: 1 },
            action: super::ClickAction::ClarifyNext,
        });
    }
    if let Some(kx) = hint.find(skip_txt) {
        let bx = pop.x + 1 + hint[..kx].chars().count() as u16;
        let bw = skip_txt.chars().count() as u16;
        hits.push(super::HitBox {
            rect: Rect { x: bx, y: pop.y + pop.height - 1, width: bw, height: 1 },
            action: super::ClickAction::ClarifySkip,
        });
    }
    let block = Block::bordered()
        .border_type(hud_border(pal, true))
        .border_style(style(pal.border_active))
        .style(surface_style(pal))
        .title(Span::styled(title, style(pal.accent).add_modifier(Modifier::BOLD)))
        .title_bottom(Span::styled(hint, style(pal.muted)));
    f.render_widget(Clear, pop);
    f.render_widget(Paragraph::new(body).block(block), pop);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qs() -> Vec<AskQ> {
        vec![
            AskQ { question: "Bahasa?".into(), options: vec!["Rust".into(), "Go".into()], multi: false },
            AskQ { question: "Fitur?".into(), options: vec!["a".into(), "b".into(), "c".into()], multi: true },
            AskQ { question: "Nama?".into(), options: vec![], multi: false },
        ]
    }

    fn new() -> Question {
        let (tx, _rx) = oneshot::channel();
        Question::new(qs(), tx)
    }

    fn type_str(q: &mut Question, s: &str) {
        for c in s.chars() {
            q.key(KeyCode::Char(c), false);
        }
    }

    #[test]
    fn enter_picks_highlighted_and_moves_on() {
        let mut q = new();
        q.key(KeyCode::Down, false);
        assert_eq!(q.key(KeyCode::Enter, false), Out::Stay);
        assert_eq!(q.answers[0].picked, vec![1]);
        assert_eq!(q.cur, 1);
    }

    #[test]
    fn single_select_replaces_multi_accumulates() {
        let mut q = new();
        q.key(KeyCode::Char('1'), false);
        q.key(KeyCode::Char('2'), false);
        assert_eq!(q.answers[0].picked, vec![1]);
        q.key(KeyCode::Right, false);
        q.key(KeyCode::Char('3'), false);
        q.key(KeyCode::Char('1'), false);
        assert_eq!(q.answers[1].picked, vec![0, 2]);
        q.key(KeyCode::Char('3'), false);
        assert_eq!(q.answers[1].picked, vec![0]);
    }

    #[test]
    fn typing_goes_to_custom_row_even_with_options_picked() {
        let mut q = new();
        q.key(KeyCode::Char('1'), false);
        type_str(&mut q, "xyz");
        assert_eq!(q.answers[0].text, "xyz");
        assert_eq!(q.answers[0].picked, vec![0]);
        q.key(KeyCode::Backspace, false);
        assert_eq!(q.answers[0].text, "xy");
        // Di kolom ketik, angka dan spasi adalah teks biasa.
        type_str(&mut q, "1 2");
        assert_eq!(q.answers[0].text, "xy1 2");
    }

    #[test]
    fn open_question_has_only_the_text_row() {
        let mut q = new();
        q.go(2);
        assert!(q.on_custom());
        type_str(&mut q, "zero");
        assert_eq!(q.key(KeyCode::Enter, false), Out::Submit);
        assert_eq!(q.answers[2].text, "zero");
    }

    #[test]
    fn paste_never_picks_or_submits() {
        let mut q = new();
        assert_eq!(q.key(KeyCode::Enter, true), Out::Stay);
        q.key(KeyCode::Char('1'), true);
        assert!(q.answers[0].picked.is_empty());
        assert_eq!(q.answers[0].text, "1");
        assert_eq!(q.cur, 0);
    }

    #[test]
    fn navigation_keeps_answers_and_esc_skips() {
        let mut q = new();
        q.key(KeyCode::Char('2'), false);
        q.key(KeyCode::Right, false);
        q.key(KeyCode::Left, false);
        assert_eq!(q.answers[0].picked, vec![1]);
        assert_eq!(q.key(KeyCode::Esc, false), Out::Skip);
    }

    #[test]
    fn draws_in_small_terminals() {
        use ratatui::{backend::TestBackend, Terminal};
        let pal = Palette::from_theme("dark");
        let mut q = new();
        type_str(&mut q, "catatan panjang sekali yang pasti dibungkus ke beberapa baris di terminal sempit");
        for (w, h) in [(80, 24), (30, 8), (12, 4)] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|f| {
                let area = f.area();
                let input = Rect { x: 0, y: area.height.saturating_sub(3), width: area.width, height: 3 };
                draw(f, area, input, &q, &pal);
            })
            .unwrap();
        }
    }
}
