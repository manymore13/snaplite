use tiny_skia::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    None,
    Rect,
    Ellipse,
    Arrow,
    Brush,
    Mosaic,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeSize {
    Small,
    Medium,
    Large,
}

impl StrokeSize {
    pub fn stroke_width(self, scale: f32) -> f32 {
        let base = match self {
            Self::Small => 2.0,
            Self::Medium => 5.5,
            Self::Large => 11.0,
        };
        base * scale
    }

    pub fn font_size(self, scale: f32) -> f32 {
        let base = match self {
            Self::Small => 15.0,
            Self::Medium => 23.0,
            Self::Large => 34.0,
        };
        base * scale
    }

    pub fn mosaic_radius(self, scale: f32) -> f32 {
        let base = match self {
            Self::Small => 10.0,
            Self::Medium => 22.0,
            Self::Large => 38.0,
        };
        base * scale
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn to_skia(self) -> Color {
        Color::from_rgba8(self.r, self.g, self.b, self.a)
    }
}

/// WeChat Screenshot 6-color annotation palette.
pub const PALETTE: [Rgba; 6] = [
    Rgba::rgb(0xFA, 0x51, 0x51), // WeChat Red (default)
    Rgba::rgb(0xFF, 0xC3, 0x00), // Yellow
    Rgba::rgb(0x07, 0xC1, 0x60), // WeChat Green
    Rgba::rgb(0x10, 0xAE, 0xFF), // Blue
    Rgba::rgb(0x18, 0x18, 0x18), // Black
    Rgba::rgb(0xFF, 0xFF, 0xFF), // White
];

#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    Rect {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgba,
        stroke_width: f32,
    },
    Ellipse {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgba,
        stroke_width: f32,
    },
    Arrow {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgba,
        stroke_width: f32,
    },
    Brush {
        points: Vec<(f32, f32)>,
        color: Rgba,
        stroke_width: f32,
    },
    Mosaic {
        points: Vec<(f32, f32)>,
        radius: f32,
        block_size: u32,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        color: Rgba,
        font_size: f32,
    },
}

#[derive(Debug, Default, Clone)]
pub struct UndoStack {
    items: Vec<Annotation>,
    redo_items: Vec<Annotation>,
}

impl UndoStack {
    pub fn push(&mut self, ann: Annotation) {
        self.items.push(ann);
        self.redo_items.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(last) = self.items.pop() {
            self.redo_items.push(last);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_items.pop() {
            self.items.push(next);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.items.is_empty()
    }

    #[allow(dead_code)]
    pub fn can_redo(&self) -> bool {
        !self.redo_items.is_empty()
    }

    pub fn items(&self) -> &[Annotation] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_stack_behavior() {
        let mut stack = UndoStack::default();
        assert!(!stack.can_undo());
        assert!(!stack.can_redo());

        let a1 = Annotation::Rect {
            x1: 0.0,
            y1: 0.0,
            x2: 10.0,
            y2: 10.0,
            color: PALETTE[0],
            stroke_width: 3.0,
        };
        let a2 = Annotation::Ellipse {
            x1: 5.0,
            y1: 5.0,
            x2: 20.0,
            y2: 20.0,
            color: PALETTE[1],
            stroke_width: 4.0,
        };

        stack.push(a1.clone());
        stack.push(a2.clone());
        assert_eq!(stack.items().len(), 2);

        assert!(stack.undo());
        assert_eq!(stack.items().len(), 1);
        assert!(stack.can_redo());

        assert!(stack.redo());
        assert_eq!(stack.items().len(), 2);
        assert!(!stack.can_redo());

        // Pushing after undo clears redo branch.
        assert!(stack.undo());
        stack.push(a1);
        assert!(!stack.can_redo());
        assert_eq!(stack.items().len(), 2);
    }
}
