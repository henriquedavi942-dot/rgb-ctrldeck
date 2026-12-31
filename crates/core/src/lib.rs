pub mod color;
pub mod component_library;
pub mod config;
pub mod device_hub;
pub mod effects;
pub mod effects_library;
pub mod ipc;
pub mod layer_stack;
pub mod layout;
pub mod lcd_scene;
pub mod network_devices;
pub mod profile_bundle;
pub mod strimer;

pub use color::Rgb;
pub use config::{
    ChannelConfig, ColorMode, ColorfulSyncMode, EngineConfig, LcdConfig, NightModeConfig, Profile,
};
pub use effects::{
    EffectKind, LoadMetric, apply_channel_adjustments, render_ambient_frame, render_audio_frame,
    render_frame, render_frame_with_telemetry, sample_effect_canvas,
};
pub use ipc::{DeviceStatus, IpcRequest, IpcResponse, PIPE_NAME, PreviewSnapshot};
pub use layout::{CANVAS_HEIGHT, CANVAS_WIDTH, CanvasLayout, LayoutComponent, sample_layout};
pub use lcd_scene::{
    LcdColorCalibration, LcdLayer, LcdLayerKind, LcdLayoutPreset, LcdMetric, LcdMode, LcdRotation,
    LcdSceneConfig, LcdStyle, LcdThemeMode, ModuleRow, PlaylistEntry, compute_adaptive_rects,
};
pub use strimer::{FiveRowsStrimerParams, FiveRowsStrimerState, RowSubEffect};
