mod control;
mod output;
mod syslog;

use i3_ipc::{
    I3Stream,
    event::{Event, Subscribe},
};
use std::io;

fn main() -> io::Result<()> {
    let mut control = control::Control::default();
    let mut output_handler = output::OutputHandler::new()?;
    let mut i3 = I3Stream::conn_sub([Subscribe::Output, Subscribe::Tick, Subscribe::Shutdown])?;

    syslog::write(
        "user.info",
        "Listening for i3 output, tick and shutdown events",
    );

    for event in i3.listen() {
        let event = event?;

        if let Event::Tick(tick) = &event
            && !tick.first
            && let Some(enabled) = control.handle_tick(&tick.payload)
        {
            syslog::write(
                "user.info",
                if enabled {
                    "Debug enabled"
                } else {
                    "Debug disabled"
                },
            );
        }

        if control.debug_enabled() {
            syslog::write("user.debug", &format!("{event:?}"));
        }
        if let Event::Shutdown(shutdown) = &event {
            syslog::write(
                "user.info",
                &format!("i3 shutdown: {:?}; stopping event manager", shutdown.change),
            );
            break;
        }

        if matches!(event, Event::Output(_)) {
            match output_handler.handle() {
                Ok(Some(message)) => syslog::write("user.info", &message),
                Ok(None) => (),
                Err(error) => {
                    syslog::write("user.err", &format!("Output handler: {error}"));
                }
            }
        }
    }

    Ok(())
}
