//! The split form in a real Make Split Images window, drawn by a headless platform. Its own test
//! binary, since a process can set Slint's platform only once.

use std::rc::Rc;

use autosplit::gui::preset_form::CompareBy;
use autosplit::gui::set_compare_choices;
use autosplit::gui::ui::{MakerWindow, SplitValues};
use autosplit_core::compare::ComparisonMethod;
use slint::ComponentHandle;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

#[test]
fn only_the_fade_choice_shows_the_fade_fields() {
    // Arrange
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless { window })).unwrap();
    let maker = MakerWindow::new().unwrap();
    set_compare_choices(&maker);
    let values = maker.global::<SplitValues>();
    let shows_fade = |by: CompareBy| {
        values.set_compare(by.index() as i32);
        values.get_fade()
    };

    // Act
    let fade = shows_fade(CompareBy::Fade);
    let last_method = shows_fade(CompareBy::Screenshot(ComparisonMethod::Edges));

    // Assert
    assert_eq!((fade, last_method), (true, false));
}
