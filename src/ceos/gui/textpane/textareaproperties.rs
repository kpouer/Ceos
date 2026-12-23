use crate::ceos::buffer::Buffer;
use crate::ceos::gui::textpane::caret_position::CaretPosition;
use crate::ceos::gui::textpane::gutter::Gutter;
use crate::ceos::gui::textpane::interaction_mode::InteractionMode;
use crate::ceos::gui::textpane::renderer::caret_renderer::CaretRenderer;
use crate::ceos::gui::textpane::renderer::renderer_manager::{
    CARET_LAYER, HIGHLIGHT_LAYER, RendererManager, SELECTION_LAYER, TEXT_LAYER,
};
use crate::ceos::gui::textpane::renderer::selection_renderer::SelectionRenderer;
use crate::ceos::gui::textpane::renderer::text_renderer::TextRenderer;
use crate::ceos::highlight_painter::HighlightPainter;
use crate::event::Event;
use buffer_core::caret_state::CaretState;
use buffer_core::position::Position;
use buffer_core::text_range::Selection;
use buffer_core::text_range::TextRange;
use eframe::emath::{Rect, Vec2};
use eframe::epaint::FontId;
use highlight::manager::HighlightManager;
use log::{debug, info, warn};
use std::cmp;
use std::ops::Range;
use std::sync::mpsc::Sender;

pub(crate) const DEFAULT_LINE_HEIGHT: f32 = 16.0;
pub(crate) const MAX_COPY_SIZE: usize = 10 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct TextAreaProperties {
    pub(crate) buffer: Buffer,
    pub(crate) line_height: f32,
    pub(crate) font_id: FontId,
    pub(crate) char_width: f32,
    pub(crate) renderer_manager: RendererManager,
    pub(crate) caret_position: CaretPosition,
    selection: Option<Selection>,
    pub(crate) interaction_mode: InteractionMode,
    pub(crate) scroll_offset: Vec2,
    pub(crate) highlight_manager: HighlightManager,
}

impl TextAreaProperties {
    pub(crate) fn new(sender: Sender<Event>) -> TextAreaProperties {
        let font_id = FontId::new(DEFAULT_LINE_HEIGHT, egui::FontFamily::Monospace);
        let mut renderer_manager = RendererManager::default();
        renderer_manager.add_renderer(TEXT_LAYER, Box::new(TextRenderer::new(font_id.clone())));
        renderer_manager.add_renderer(SELECTION_LAYER, Box::new(SelectionRenderer));
        renderer_manager.add_renderer(CARET_LAYER, Box::new(CaretRenderer));
        renderer_manager.add_renderer(HIGHLIGHT_LAYER, Box::new(HighlightPainter));
        #[cfg(debug_assertions)]
        let buffer = Buffer::lorem_ipsum(sender);
        #[cfg(not(debug_assertions))]
        let buffer = Buffer::new_empty_buffer(sender);
        Self {
            buffer,
            renderer_manager,
            line_height: DEFAULT_LINE_HEIGHT,
            font_id,
            char_width: 0.0,
            caret_position: CaretPosition::ZERO,
            selection: None,
            interaction_mode: InteractionMode::Selection,
            scroll_offset: Vec2::ZERO,
            highlight_manager: HighlightManager::default(),
        }
    }

    #[inline]
    pub(crate) const fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    pub(crate) fn set_selection(&mut self, mut selection: Selection) {
        info!("set_selection {selection}");
        if !self.buffer.normalize_selection(&mut selection) {
            warn!("Selection is invalid {selection:?}");
            self.clear_selection();
            return;
        }
        self.selection = Some(selection);
    }

    pub(crate) fn select_all(&mut self) {
        info!("select_all");
        if self.buffer.len() == 0 {
            return;
        }
        self.selection = Some(Selection::new(
            Position::ZERO,
            Position::new(
                self.buffer.line_count() - 1,
                self.buffer.line_text(self.buffer.line_count() - 1).len(),
            ),
        ));
    }

    #[inline]
    pub(crate) fn clear_selection(&mut self) {
        info!("clear_selection");
        self.selection = None
    }

    pub(crate) fn insert_highlight(&mut self) {
        if let Some(selection) = &self.selection
            && selection.is_single_line()
        {
            let text = self.buffer.get_text(selection);
            let highlight = self.highlight_manager.create_highlight(text);
            let _ = self.buffer.sender.send(Event::AddHighlight(highlight));
        }
    }

    pub(crate) fn set_interaction_mode(&mut self, mode: InteractionMode) {
        info!("set interaction mode: {mode:?}");
        self.interaction_mode = mode;
        if mode == InteractionMode::Column {
            self.clear_selection();
        }
    }

    pub(crate) fn set_font_id(&mut self, font_id: FontId) {
        self.font_id = font_id.clone();
        self.char_width = 0.0;
        self.line_height = font_id.size;
        self.renderer_manager.set_font_id(font_id);
    }

    pub(crate) fn set_buffer(&mut self, buffer: Buffer) {
        info!(
            "set buffer: {:?}, line count: {}",
            buffer.path,
            buffer.line_count()
        );
        self.caret_position = CaretPosition::ZERO;
        self.buffer = buffer
    }

    /// Sets the first visible line of the buffer in the view.
    ///
    /// This function adjusts the scroll offset based on the specified line,
    /// ensuring that the given line becomes the first visible line in the buffer view.
    /// If the provided line number exceeds the total number of lines in the buffer,
    /// it will be clamped to the maximum line count.
    ///
    /// # Parameters
    /// - `line`: The index of the line to set as the first visible line in the view.
    pub(crate) fn set_first_line(&mut self, line: usize) {
        info!("set first line: {line}");
        let line = line.min(self.buffer.line_count());
        self.scroll_offset.y = self.line_height * (line.saturating_sub(1) as f32);
    }

    pub(crate) const fn x_to_column(&self, x: f32) -> usize {
        // no idea why I have to do that when dragging
        if x < self.char_width {
            0
        } else {
            (x / self.char_width).round() as usize
        }
    }

    pub(crate) const fn y_to_line(&self, y: f32) -> usize {
        (y / self.line_height).floor() as usize
    }

    #[inline]
    pub(crate) fn gutter_width(&self) -> f32 {
        Gutter::gutter_width(self.char_width, self.buffer.line_count())
    }

    #[inline]
    pub(crate) fn text_bounds(&self) -> Vec2 {
        Vec2::new(self.text_width(), self.text_height())
    }

    #[inline]
    pub(crate) fn text_width(&self) -> f32 {
        self.buffer.max_line_length() as f32 * self.char_width
    }

    #[inline]
    pub(crate) fn text_height(&self) -> f32 {
        self.line_height * self.buffer.line_count() as f32
    }

    pub(crate) fn get_row_range_for_rect(&self, rect: Rect) -> Range<usize> {
        let min_row = (rect.top() / self.line_height) as usize;
        let max_row = cmp::min(
            1 + (rect.bottom() / self.line_height) as usize,
            self.buffer.line_count(),
        );
        min_row..max_row
    }

    pub(crate) fn replace_selection(&mut self, text: &str) {
        self.delete_selection();
        for ch in text.chars() {
            if ch == '\r' || ch == '\x08' || ch == '\x7f' {
                continue;
            }
            self.buffer.insert_char(self.caret_position.position, ch);
            if ch == '\n' {
                self.caret_position.position.line += 1;
                self.caret_position.position.column = 0;
            } else {
                self.caret_position.position.column += 1;
            }
        }
        self.caret_position.reset_virtual_column();
    }

    /// Delete the selection content if there is one.
    pub(crate) fn delete_selection(&mut self) {
        if let Some(selection) = self.selection.take() {
            info!("delete selection {selection:?}");
            self.buffer.delete_range(selection);
            self.caret_position.position = selection.start;
            self.caret_position.reset_virtual_column();
        } else {
            info!("delete selection: no selection");
        }
    }

    pub(crate) fn copy(&mut self, ctx: &egui::Context) {
        info!("copy");
        if let Some(selection) = &self.selection {
            let mut text = String::with_capacity(5000);
            let start_line = selection.start.line;
            let end_line = selection.end.line;

            for line_idx in start_line..=end_line {
                let line_text = self.buffer.line_text(line_idx);
                let start_col = if line_idx == start_line {
                    selection.start.column
                } else {
                    0
                };
                let end_col = if line_idx == end_line {
                    selection.end.column
                } else {
                    line_text.len()
                };

                text.push_str(&line_text[start_col..end_col]);
                if line_idx < end_line {
                    text.push('\n');
                }
                if text.len() > MAX_COPY_SIZE {
                    // todo do a real egui thing
                    info!(
                        "Copy aborted: selection size {} exceeds limit {}",
                        text.len(),
                        MAX_COPY_SIZE
                    );
                    return;
                }
            }
            debug!("About to copy: {text}");
            ctx.copy_text(text);
        }
    }

    pub(crate) fn cut(&mut self, ctx: &egui::Context) {
        self.copy(ctx);
        self.delete_selection();
    }

    pub(crate) fn go_to_prev_char(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        if !select {
            // we take the selection because we wan't to clear it
            if let Some(selection) = self.selection.take() {
                self.caret_position.position = selection.start;
                self.caret_position.reset_virtual_column();
                return;
            }
        }
        if self.caret_position.position.column > 0 {
            self.caret_position.position.column -= 1;
        } else if self.caret_position.position.line > 0 {
            self.caret_position.position.line -= 1;
            self.caret_position.position.column =
                self.buffer.line_length(self.caret_position.position.line);
        }

        self.caret_position.reset_virtual_column();

        if select {
            self.update_selection_after_caret_move(old_caret_position.position, select);
        } else {
            self.clear_selection();
        }
    }

    pub(crate) fn go_to_next_char(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        if !select {
            // we take the selection because we wan't to clear it
            if let Some(selection) = self.selection.take() {
                self.caret_position.position = selection.end;
                self.caret_position.reset_virtual_column();
                return;
            }
        }
        if self.caret_position.position.column
            < self.buffer.line_length(self.caret_position.position.line)
        {
            self.caret_position.position.column += 1;
        } else if self.caret_position.position.line < self.buffer.line_count() - 1 {
            self.caret_position.position.line += 1;
            self.caret_position.position.column = 0;
        }

        self.caret_position.reset_virtual_column();

        if select {
            self.update_selection_after_caret_move(old_caret_position.position, select);
        }
    }

    pub(crate) fn go_to_prev_line(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        if self.caret_position.position.line > 0 {
            self.caret_position.position.line -= 1;
            self.caret_position.position.column = self
                .caret_position
                .position
                .column
                .min(self.buffer.line_length(self.caret_position.position.line))
                .max(self.caret_position.virtual_column);

            self.update_selection_after_caret_move(old_caret_position.position, select);
        }
    }

    pub(crate) fn go_to_next_line(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        if self.caret_position.position.line < self.buffer.line_count() {
            self.caret_position.position.line += 1;
            self.caret_position.position.column = self
                .caret_position
                .position
                .column
                .min(self.buffer.line_length(self.caret_position.position.line))
                .max(self.caret_position.virtual_column);
        }

        self.update_selection_after_caret_move(old_caret_position.position, select);
    }

    pub(crate) fn go_to_start_of_buffer(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        self.caret_position = CaretPosition::ZERO;
        self.update_selection_after_caret_move(old_caret_position.position, select);
    }

    pub(crate) fn go_to_start_of_line(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        self.caret_position.position.column = 0;
        self.caret_position.virtual_column = 0;
        self.update_selection_after_caret_move(old_caret_position.position, select);
    }

    pub(crate) fn go_to_end_of_line(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        let current_line_length = self.buffer.line_text(self.caret_position.position.line);
        self.caret_position.position.column = current_line_length.len();
        self.caret_position.reset_virtual_column();
        self.update_selection_after_caret_move(old_caret_position.position, select);
    }

    pub(crate) fn go_to_end_of_buffer(&mut self, select: bool) {
        let old_caret_position = self.caret_position;
        let current_line_length = self.buffer.line_text(self.buffer.line_count() - 1);
        self.caret_position.position.line = self.buffer.line_count().saturating_sub(1);
        self.caret_position.position.column = current_line_length.len();
        self.caret_position.reset_virtual_column();
        self.update_selection_after_caret_move(old_caret_position.position, select);
    }

    fn update_selection_after_caret_move(&mut self, old_caret_position: Position, select: bool) {
        if !select {
            self.clear_selection();
            return;
        }

        if let Some(mut selection) = self.selection.take() {
            if selection.start == old_caret_position {
                selection.start = self.caret_position.position;
            } else if selection.end == old_caret_position {
                selection.end = self.caret_position.position;
            } else {
                warn!(
                    "That's a surprise, old_caret_position {old_caret_position} is neither start nor end of selection {selection:?}"
                );
            };
            if !selection.is_empty() {
                self.set_selection(selection);
            }
            return;
        }
        self.set_selection(Selection::new(
            old_caret_position,
            self.caret_position.position,
        ));
    }

    pub(crate) fn input_enter(&mut self) {
        self.delete_selection();
        self.buffer.insert_newline(self.caret_position.position);
        self.caret_position.position.line += 1;
        self.caret_position.position.column = 0;
        self.caret_position.reset_virtual_column();
    }

    pub(crate) fn input_backspace(&mut self) {
        if self.selection.is_some() {
            self.delete_selection();
            return;
        }

        if self.caret_position.position.column > 0 {
            let range = TextRange::new(
                self.caret_position.position.move_left(),
                self.caret_position.position,
            );
            self.buffer.delete_range(range);
            self.caret_position.position.column -= 1;
            self.caret_position.reset_virtual_column();
        } else if self.caret_position.position.line > 0 {
            // column is 0, but we need to go to the previous line
            let prev_line_idx = self.caret_position.position.line - 1;
            let prev_line_len = self.buffer.line_text(prev_line_idx).len();
            let range = TextRange::new(
                Position::new(prev_line_idx, prev_line_len),
                Position::new(self.caret_position.position.line, 0),
            );
            self.buffer.delete_range(range);
            self.caret_position.position.line = prev_line_idx;
            self.caret_position.position.column = prev_line_len;
            self.caret_position.reset_virtual_column();
        }
    }

    pub(crate) fn undo(&mut self) {
        info!("undo");
        if let Some(caret_state) = self.buffer.undo() {
            self.apply_caret_state(caret_state);
        }
    }

    pub(crate) fn redo(&mut self) {
        info!("redo");
        if let Some(caret_state) = self.buffer.redo() {
            self.apply_caret_state(caret_state);
        }
    }

    fn apply_caret_state(&mut self, caret_state: CaretState) {
        match caret_state {
            CaretState::Selection(selection) => self.set_selection(selection),
            CaretState::Position(position) => {
                self.clear_selection();
                self.caret_position.position = position;
                self.caret_position.reset_virtual_column();
            }
        }
    }

    pub(crate) fn input_delete(&mut self) {
        if self.selection.is_some() {
            self.delete_selection();
            return;
        }

        let line_len = self
            .buffer
            .line_text(self.caret_position.position.line)
            .len();
        let line_count = self.buffer.line_count();
        if self.caret_position.position.column < line_len {
            let range = TextRange::new(
                self.caret_position.position,
                self.caret_position.position.move_right(),
            );
            self.buffer.delete_range(range);
        } else if self.caret_position.position.line + 1 < line_count {
            let range = TextRange::new(
                Position::new(self.caret_position.position.line, line_len),
                Position::new(self.caret_position.position.line + 1, 0),
            );
            self.buffer.delete_range(range);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffer_core::position::Position;
    use rstest::rstest;
    use std::sync::mpsc;

    fn create_test_textarea(text: &str) -> TextAreaProperties {
        let (sender, _receiver) = mpsc::channel();
        let mut textarea = TextAreaProperties::new(sender);
        textarea.select_all();
        textarea.replace_selection(text);
        textarea
    }

    #[rstest]
    #[case("abc", Position { line: 0, column: 2 }, Position { line: 0, column: 1 })] //test_go_to_prev_char_within_line
    #[case("abc\nx", Position { line: 1, column: 0 }, Position { line: 0, column: 3 })] //test_go_to_prev_char_to_previous_line
    #[case("", Position::ZERO, Position::ZERO)] //test_go_to_prev_char_at_start_of_buffer
    fn test_go_to_prev_char(
        #[case] text: &str,
        #[case] start_position: Position,
        #[case] expected_position: Position,
    ) {
        let mut textarea = create_test_textarea(text);
        textarea.caret_position = CaretPosition::from_position(start_position);

        textarea.go_to_prev_char(false);

        assert_eq!(textarea.caret_position.position, expected_position);
        assert_eq!(
            textarea.caret_position.virtual_column,
            expected_position.column
        );
    }

    #[rstest]
    #[case("abc", Position::ZERO, Position { line: 0, column: 1 })] //test_go_to_next_char_within_line
    #[case("abc\nx", Position { line: 0, column: 3 }, Position { line: 1, column: 0 })] //test_go_to_next_char_to_next_line
    #[case("ab", Position { line: 0, column: 2 }, Position { line: 0, column: 2 })] //test_go_to_next_char_at_end_of_buffer
    fn test_go_to_next_char(
        #[case] text: &str,
        #[case] start_position: Position,
        #[case] expected_position: Position,
    ) {
        let mut textarea = create_test_textarea(text);
        textarea.caret_position = CaretPosition::from_position(start_position);

        textarea.go_to_next_char(false);

        assert_eq!(textarea.caret_position.position, expected_position);
        assert_eq!(
            textarea.caret_position.virtual_column,
            expected_position.column
        );
    }

    #[test]
    fn test_handle_text_single_char() {
        let mut textarea = create_test_textarea("");
        textarea.caret_position = CaretPosition::ZERO;

        textarea.replace_selection("a");

        assert_eq!(textarea.buffer.line_text(0), "a");
        assert_eq!(textarea.caret_position.position.line, 0);
        assert_eq!(textarea.caret_position.position.column, 1);
    }

    #[test]
    fn test_handle_text_with_newline() {
        let textarea = create_test_textarea("ab\ncd");

        assert_eq!(textarea.buffer.line_text(0), "ab");
        assert_eq!(textarea.buffer.line_text(1), "cd");
        assert_eq!(textarea.caret_position.position.line, 1);
        assert_eq!(textarea.caret_position.position.column, 2);
    }

    #[test]
    fn test_handle_text_filters_control_chars() {
        let textarea = create_test_textarea("a\rb\x08c\x7fd");

        assert_eq!(textarea.buffer.line_text(0), "abcd");
        assert_eq!(textarea.caret_position.position.column, 4);
    }

    #[test]
    fn test_delete_selection_with_selection() {
        let mut textarea = create_test_textarea("abc");
        textarea.set_selection(Selection {
            start: Position::ZERO,
            end: Position { line: 0, column: 2 },
        });

        textarea.delete_selection();

        assert_eq!(textarea.buffer.line_text(0), "c");
        assert_eq!(textarea.caret_position, CaretPosition::ZERO);
        assert!(textarea.selection.is_none());
    }

    #[test]
    fn test_delete_selection_no_selection() {
        let mut textarea = create_test_textarea("ab");
        textarea.clear_selection();

        textarea.delete_selection();

        assert_eq!(textarea.buffer.line_text(0), "ab");
    }

    #[test]
    fn test_go_to_start_of_buffer() {
        let mut textarea = create_test_textarea("a\nb");
        textarea.caret_position = CaretPosition::from_position(Position { line: 1, column: 1 });
        textarea.set_selection(Selection {
            start: Position::ZERO,
            end: Position { line: 1, column: 1 },
        });

        textarea.go_to_start_of_buffer(false);

        assert_eq!(textarea.caret_position, CaretPosition::ZERO);
        assert!(textarea.selection.is_none());
    }

    #[test]
    fn test_go_to_start_of_line() {
        let mut textarea = create_test_textarea("abc");
        textarea.caret_position = CaretPosition::from_position(Position { line: 0, column: 2 });

        textarea.go_to_start_of_line(false);

        assert_eq!(textarea.caret_position, CaretPosition::ZERO);
        assert!(textarea.selection.is_none());
    }

    #[test]
    fn test_go_to_end_of_line() {
        let mut textarea = create_test_textarea("abc");
        textarea.caret_position = CaretPosition::ZERO;

        textarea.go_to_end_of_line(false);

        assert_eq!(textarea.caret_position.position.line, 0);
        assert_eq!(textarea.caret_position.position.column, 3);
        assert!(textarea.selection.is_none());
    }

    #[test]
    fn test_go_to_end_of_buffer() {
        let mut textarea = create_test_textarea("a\nbc");
        textarea.caret_position = CaretPosition::ZERO;

        textarea.go_to_end_of_buffer(false);

        assert_eq!(textarea.caret_position.position.line, 1);
        assert_eq!(textarea.caret_position.position.column, 2);
        assert!(textarea.selection.is_none());
    }

    #[test]
    fn test_input_enter() {
        let mut textarea = create_test_textarea("ab");
        textarea.caret_position = CaretPosition::from_position(Position { line: 0, column: 1 });

        textarea.input_enter();

        assert_eq!(textarea.buffer.line_text(0), "a");
        assert_eq!(textarea.buffer.line_text(1), "b");
        assert_eq!(textarea.caret_position.position.line, 1);
        assert_eq!(textarea.caret_position.position.column, 0);
    }

    #[test]
    fn test_input_backspace_within_line() {
        let mut textarea = create_test_textarea("abc");
        textarea.caret_position = CaretPosition::from_position(Position { line: 0, column: 2 });

        textarea.input_backspace();

        assert_eq!(textarea.buffer.line_text(0), "ac");
        assert_eq!(textarea.caret_position.position.line, 0);
        assert_eq!(textarea.caret_position.position.column, 1);
    }

    #[test]
    fn test_input_backspace_at_line_start() {
        let mut textarea = create_test_textarea("ab\nc");
        textarea.caret_position = CaretPosition::from_position(Position { line: 1, column: 0 });

        textarea.input_backspace();

        assert_eq!(textarea.buffer.line_text(0), "abc");
        assert_eq!(textarea.buffer.line_count(), 1);
        assert_eq!(textarea.caret_position.position.line, 0);
        assert_eq!(textarea.caret_position.position.column, 2);
    }

    #[test]
    fn test_input_backspace_with_selection() {
        let mut textarea = create_test_textarea("abc");
        textarea.caret_position = CaretPosition::from_position(Position { line: 0, column: 2 });
        textarea.set_selection(Selection {
            start: Position::ZERO,
            end: Position { line: 0, column: 2 },
        });

        textarea.input_backspace();

        assert_eq!(textarea.buffer.line_text(0), "c");
        assert_eq!(textarea.caret_position, CaretPosition::ZERO);
        assert!(textarea.selection.is_none());
    }

    #[test]
    fn test_input_delete_within_line() {
        let mut textarea = create_test_textarea("abc");
        textarea.caret_position = CaretPosition::from_position(Position { line: 0, column: 1 });

        textarea.input_delete();

        assert_eq!(textarea.buffer.line_text(0), "ac");
        assert_eq!(textarea.caret_position.position.line, 0);
        assert_eq!(textarea.caret_position.position.column, 1);
    }

    #[test]
    fn test_input_delete_at_line_end() {
        let mut textarea = create_test_textarea("ab\nc");
        textarea.caret_position = CaretPosition::from_position(Position { line: 0, column: 2 });

        textarea.input_delete();

        assert_eq!(textarea.buffer.line_text(0), "abc");
        assert_eq!(textarea.buffer.line_count(), 1);
        assert_eq!(textarea.caret_position.position.line, 0);
        assert_eq!(textarea.caret_position.position.column, 2);
    }

    #[test]
    fn test_input_delete_with_selection() {
        let mut textarea = create_test_textarea("abc");
        textarea.caret_position = CaretPosition::ZERO;
        textarea.set_selection(Selection {
            start: Position::ZERO,
            end: Position { line: 0, column: 2 },
        });

        textarea.input_delete();

        assert_eq!(textarea.buffer.line_text(0), "c");
        assert_eq!(textarea.caret_position, CaretPosition::ZERO);
        assert!(textarea.selection.is_none());
    }
}
