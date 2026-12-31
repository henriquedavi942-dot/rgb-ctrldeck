//! Drivers de hardware do RGB CtrlDeck (todos com modo simulado obrigatório).
//!
//! Referências de protocolo documentadas em `docs/protocolos/`.
//! Nenhum código proprietário foi copiado.

pub mod artnet_dmx;
pub mod colorful_mb;
pub mod deeprgb_e8;
pub mod ene_dram;
pub mod jungle_leopard_lcd;
pub mod lcd_compositor;
pub mod openrgb_protocol;
pub mod scanner;
pub mod wled_udp;
