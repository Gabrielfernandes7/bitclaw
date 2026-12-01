//! Adaptadores de provedor: traduzem o core para a API de cada provedor de modelos.

#[cfg(feature = "http")]
mod lines;
#[cfg(feature = "http")]
pub mod ollama;
#[cfg(feature = "http")]
pub mod openrouter;
