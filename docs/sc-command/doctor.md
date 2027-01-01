# Doctor checks

`Doctor` supplies a name and an asynchronous check returning `Finding` values.
Each finding has a level (`ok`, `warn`, or `error`), message and hint. Checks
report unhealthy conditions as findings; an error-level finding does not prevent
the remaining checks from running.

Subsystems and consumers both use `Doctors::register`. Clones share registrations,
including checks registered after the operation is added. Checks execute in
registration order, without holding the registration lock while checking.

```rust
use sc_command::{Doctor, DoctorLevel, Doctors, Finding, Ops};
use std::{future::Future, pin::Pin};

struct ConsumerCheck {
    ready: bool,
}

impl Doctor for ConsumerCheck {
    fn name(&self) -> &str {
        "consumer"
    }

    fn check(&self) -> Pin<Box<dyn Future<Output = Vec<Finding>> + Send + '_>> {
        Box::pin(async move {
            vec![Finding {
                level: if self.ready { DoctorLevel::Ok } else { DoctorLevel::Error },
                message: format!("consumer ready: {}", self.ready),
                hint: "Inspect the consumer's readiness state.".into(),
            }]
        })
    }
}

fn compose() -> Result<(), sc_error::Error> {
    let doctors = Doctors::new(vec!["optional_check".into()]);
    doctors.register(ConsumerCheck { ready: true });
    let mut ops = Ops::<()>::new();
    doctors.add_to(&mut ops)?;
    let _built = ops.build()?;
    Ok(())
}
```

Enable sc-command's `server` feature for operation registration. The single
operation is `system.doctor`: HTTP `POST /ops/system.doctor` and MCP tool
`system_doctor`. Both accept `{"skip": ["check_name"]}`; the list defaults to empty.
The effective skip set is the union of the configured list passed to
`Doctors::new` and the list supplied by the caller. A caller cannot re-enable a
configured skip. Skipped checks are not called.

The operation returns the findings in the usual response envelope. The daemon
registers its checks through the same interface as consumer checks. Database
adapters expose their own health probe methods; daemon composition wraps those
results in `Doctor` implementations without adding sc-command to an adapter.
