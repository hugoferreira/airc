//! Exit a fixture daemon at a named persistence boundary.
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};
use tracing_subscriber::registry::Registry;

pub const STOPPED: i32 = 86;

struct StopOn(String);

impl Layer<Registry> for StopOn {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, Registry>) {
        if event.metadata().name() == self.0 {
            // Skip the normal daemon shutdown and every Rust destructor.
            std::process::exit(STOPPED);
        }
    }
}

pub fn stop_on(event: String) {
    tracing::subscriber::set_global_default(Registry::default().with(StopOn(event))).unwrap();
}
