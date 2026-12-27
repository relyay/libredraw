include!(concat!(env!("OUT_DIR"), "/devices.rs"));

// The pre-profile settings.json format belongs to this tablet regardless of sort order.
pub use model_intangbo_s::PROFILE as LEGACY;
