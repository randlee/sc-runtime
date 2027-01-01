use super::*;

macro_rules! ai_operations {
    ($bind:ident) => {
        $bind!(AI_CREATE, ReadWrite, CreateRequest, SessionSnapshot, create);
        $bind!(AI_SEND, ReadWrite, SendRequest, SendResponse, send);
        $bind!(AI_STOP, ReadWrite, StopRequest, StopResponse, stop);
        $bind!(AI_DECIDE, ReadWrite, DecideRequest, DecideResponse, decide);
        $bind!(
            AI_EVENTS_AFTER,
            ReadOnly,
            EventsAfterRequest,
            EventsPage,
            events_after
        );
        $bind!(AI_PROFILES, ReadOnly, (), Vec<ProfileView>, profiles);
    };
}

pub fn register<X: Send + Sync + 'static, S: AiStore>(
    ops: &mut sc_command::Ops<X>,
    surfaces: sc_command::Surfaces,
    ai: Ai<S>,
) -> Result<(), Error> {
    use sc_command::AccessMode::{ReadOnly, ReadWrite};
    macro_rules! bind {
        ($name:expr, $mode:expr, $req:ty, $response:ty, $method:ident) => {{
            let ai = ai.clone();
            let name = sc_command::OpName::new($name)
                .ok_or_else(|| sc_command::codes::input_invalid("invalid AI operation name"))?;
            ops.add_with_access(name, surfaces, $mode, move |request: $req| {
                let ai = ai.clone();
                async move { ai.$method(request).await }
            });
        }};
    }
    ai_operations!(bind);
    Ok(())
}

/// Registers the AI operation schemas without opening a store or backend.
///
/// # Errors
/// Returns an input error if an operation name is invalid. Registered handlers
/// return a typed unavailable error if invoked.
pub fn describe<X: Send + Sync + 'static>(
    ops: &mut sc_command::Ops<X>,
    surfaces: sc_command::Surfaces,
) -> Result<(), Error> {
    use sc_command::AccessMode::{ReadOnly, ReadWrite};
    macro_rules! bind {
        ($name:expr, $mode:expr, $req:ty, $response:ty, $method:ident) => {{
            let name = sc_command::OpName::new($name)
                .ok_or_else(|| sc_command::codes::input_invalid("invalid AI operation name"))?;
            ops.add_with_access(name, surfaces, $mode, |_: $req| async {
                Err::<$response, Error>(crate::error::backend_unavailable("describe-only"))
            });
        }};
    }
    ai_operations!(bind);
    Ok(())
}
