//! Interface de terminal do BrickBot, com ratatui em tela cheia, como o Claude Code.
//!
//! Tela alternativa: o que estava no terminal (o `cargo run`, o shell) some ao abrir e volta ao sair.
//! A conversa, com o mascote e o cabeçalho como primeiras linhas, ocupa a parte de cima e rola com a
//! roda do mouse e com PageUp/PageDown; o editor, o rodapé e os painéis ficam fixos embaixo. Com o
//! mouse capturado o terminal não seleciona sozinho: arrastar na conversa seleciona, e soltar copia.
//!
//! O agente roda numa thread própria e fala com a interface por canais. Só este módulo escreve
//! na tela: a biblioteca continua sem imprimir nada.

pub(crate) mod brand;
mod clipboard;
mod commands;
mod diff;
mod history;
mod mention;
mod print;
mod restart;
pub mod welcome;
pub mod soul_screen;
mod transcript;
mod markdown;
mod steps;
mod state;
mod theme;
mod types;
mod view;
mod worker;

use self::commands::{ARG_COMMANDS, COMMANDS, Cmd, ModelAction, Setting, parse_context, parse_model_arg, parse_temperature, temperature_effect};
use self::history::History;
pub use self::types::{ModelFactory, Settings};
use self::types::{Next, Work};
use self::state::{AppState, MascotRequest, SkillJob};
use self::mention::Mention;
use self::view::*;
use self::worker::{Command, UiEvent, worker};
use self::theme::{GRAY, fg};
use brickbot::models::{ModelInfo, Reasoning};
use brickbot::context::Usage;
use brickbot::session::Session;
use brickbot::tools::Approver;
use crate::app::skill_install::{self, Staged};
use self::transcript::{Point, Selection, Transcript};
use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture, Event, KeyCode, KeyEvent,
    KeyEventKind, KeyModifiers, KeyboardEnhancementFlags, MouseButton, MouseEvent, MouseEventKind,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use ratatui::DefaultTerminal;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui_textarea::TextArea;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

// Máximo de linhas do editor. Passando disso, ele rola por dentro.
const MAX_EDITOR_ROWS: usize = 6;



fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------- estado da interface ----------


struct App {
    terminal: DefaultTerminal,
    commands: Sender<Command>,
    cancel: Arc<AtomicBool>,
    // `/skill install`: o download em andamento (numa thread) e a skill baixada que espera `yes` ou `no`.
    // Protocolo gráfico do terminal para o mascote (iTerm2, Kitty, Sixel). None = fallback textual.
    graphics: Option<brand::Graphics>,
    mascot_proto: Option<ratatui_image::protocol::Protocol>,
    // Estado da interface: a parte que o desenho e as teclas leem e mudam.
    state: AppState,
}


// Roda a interface até o usuário sair. `make_session` roda na thread do agente.
pub fn run<F>(settings: Settings, make_session: F, make_model: ModelFactory) -> Result<(), String>
where
    F: FnOnce(Box<dyn Approver>) -> Result<Session, String> + Send + 'static,
{
    theme::set_color(settings.color);
    let (commands, command_rx) = mpsc::channel();
    let (event_tx, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let cancel = Arc::clone(&cancel);
        let auto_yes = settings.auto_yes;
        let active = Arc::clone(&settings.model);
        let effort = Arc::clone(&settings.effort);
        let options = Arc::clone(&settings.options);
        thread::spawn(move || {
            worker(make_session, make_model, auto_yes, command_rx, event_tx, worker::Shared { cancel, active, effort, options })
        });
    }

    let enhanced = crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false);
    // Tela cheia na tela alternativa: o terminal de antes volta intacto ao sair.
    let terminal = ratatui::init();
    let mouse = settings.mouse;
    if mouse {
        let _ = execute!(io::stdout(), EnableMouseCapture);
    }
    let _ = execute!(io::stdout(), EnableBracketedPaste, EnableFocusChange);
    if enhanced {
        let _ = execute!(io::stdout(), PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES));
    }

    let graphics = if settings.graphics { brand::Graphics::detect() } else { None };
    let initial_mood = brand::opening_mood();
    let initial_proto = graphics.as_ref().and_then(|g| {
        let img = brand::frame_image(initial_mood, 0);
        g.new_protocol(img, ratatui::layout::Size::new(brand::WIDTH, view::MASCOT_ROWS)).ok()
    });

    let mut app = App {
        terminal,
        commands,
        cancel,
        graphics,
        mascot_proto: initial_proto,
        state: AppState::new(settings, initial_mood, events),
    };
    let result = app.event_loop();

    if enhanced {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
    let _ = execute!(io::stdout(), DisableBracketedPaste, DisableFocusChange);
    if mouse {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    if result.is_ok() {
        match app.state.next {
            Next::Quit => {}
            Next::Restart => return Err(restart::exec_self(&[], restart::own_args())),
            Next::Welcome => return Err(restart::exec_self(&[("BRICKBOT_WELCOME", "1")], restart::own_args())),
            Next::OpenRouter => match crate::app::openrouter_setup::run() {
                Ok(msg) => {
                    println!("{msg}");
                    return Err(restart::exec_self(&[], restart::openrouter_args()));
                }
                Err(e) => println!("OpenRouter não configurado: {e}\nRode `brickbot --openrouter` depois de `brickbot openrouter`."),
            },
        }
    }
    result
}


// A sequência que pede atenção ao terminal. OSC 9 vira notificação do sistema no iTerm2, WezTerm,
// Ghostty e kitty; o Terminal.app não a entende, então lá vai o sino (o ícone pula no Dock). O texto
// perde os caracteres de controle: nenhum deles pode fechar a sequência antes da hora.
fn alert_sequence(term_program: Option<&str>, text: &str) -> String {
    if term_program == Some("Apple_Terminal") {
        return "\x07".to_string();
    }
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    format!("\x1b]9;{clean}\x07")
}

// Quanto tempo um aviso curto fica no rodapé.
const FLASH: Duration = Duration::from_millis(2_500);
// Espera do laço: curta enquanto algo se mexe (turno, mascote, aviso, instalação de skill) e longa quando
// parado. Tecla e mouse acordam o laço na hora, então a espera longa não atrasa a digitação.
const BUSY_POLL: Duration = Duration::from_millis(80);
const IDLE_POLL: Duration = Duration::from_millis(500);

fn new_editor() -> TextArea<'static> {
    let mut ta = TextArea::default();
    ta.set_cursor_line_style(Style::default());
    ta.set_placeholder_text("Digite uma tarefa…");
    ta.set_placeholder_style(fg(GRAY));
    ta
}

impl App {
    fn event_loop(&mut self) -> Result<(), String> {
        // A abertura é a primeira coisa da conversa. Com espaço para o mascote, ele anima ali mesmo.
        let width = self.terminal.size().map_err(|e| e.to_string())?.width;
        let size = mascot_size(&self.state.settings);
        self.state.greeting = mascot_rect(Rect::new(0, 0, width, size.1), size).is_some();
        self.state.print_header().map_err(|e| e.to_string())?;
        // Redesenha só quando algo mudou: evento, mudança de estado ou animação em curso. Parado, a tela fica.
        let mut dirty = true;
        let mut was_busy = false;
        loop {
            self.state.animate_greeting().map_err(|e| e.to_string())?;
            self.state.refresh_banner().map_err(|e| e.to_string())?;
            self.state.poll_skill_job().map_err(|e| e.to_string())?;
            if self.state.flash.as_ref().is_some_and(|(at, _)| at.elapsed() >= FLASH) {
                self.state.flash = None;
            }
            let busy = self.state.work.is_some() || self.state.flash.is_some() || self.state.play.is_some() || !matches!(self.state.skill_job, SkillJob::Idle);
            if !(dirty || busy || was_busy) {
                if self.wait_and_handle(IDLE_POLL, &mut dirty)? {
                    return Ok(());
                }
                continue;
            }
            dirty = false;
            was_busy = busy;
            let size = self.terminal.size().map_err(|e| e.to_string())?;
            self.state.width = size.width;
            self.state.transcript.layout(size.width);
            let menu = self.state.menu_matches();
            let mentions = self.state.mention_matches().map(|m| m.entries).unwrap_or_default();
            // O que o modelo gera ao vivo fica embaixo, junto do editor, em até um terço da tela.
            let live_rows = view::live_lines(self.state.work.as_ref(), size.width).len().min(usize::from(size.height / 3));
            let App { terminal, mascot_proto, state, .. } = self;
            let AppState { editor, work, usage, settings, menu_index, picker, model_picker, effort_panel, palette, status_panel, stats, transcript, flash, chat_area, .. } = state;
            let view = View {
                editor,
                work: work.as_ref(),
                usage: *usage,
                settings,
                menu,
                menu_index: *menu_index,
                picker: picker.as_ref(),
                model_picker: model_picker.as_ref(),
                effort_panel: effort_panel.as_ref(),
                palette: palette.as_ref(),
                status_panel: status_panel.as_ref(),
                stats,
                transcript,
                flash: flash.as_ref().map(|(_, t)| t.as_str()),
                live_rows,
                mentions,
                mascot_image: mascot_proto.as_ref(),
            };
            terminal.draw(|f| *chat_area = draw(f, &view)).map_err(|e| e.to_string())?;
            let chat_rows = usize::from(self.state.chat_area.height);
            self.state.transcript.clamp(chat_rows);
            let wait = if busy { BUSY_POLL } else { IDLE_POLL };
            if self.wait_and_handle(wait, &mut dirty)? {
                return Ok(());
            }
            self.flush();
        }
    }

    // Entrega ao worker o que o estado pediu: primeiro o cancelamento, depois os comandos.
    fn flush(&mut self) {
        if let Some(on) = self.state.outbox.cancel.take() {
            self.cancel.store(on, Ordering::Relaxed);
        }
        for command in std::mem::take(&mut self.state.outbox.commands) {
            let _ = self.commands.send(command);
        }
        // O quadro do mascote pedido pelo estado vira a imagem do protocolo gráfico (quando há um).
        if let (Some(request), Some(g)) = (self.state.outbox.mascot.take(), &self.graphics) {
            let img = match request {
                MascotRequest::Frame(mascot) => brand::frame_image(mascot.mood, mascot.ms),
                MascotRequest::Resting => brand::resting_image().clone(),
            };
            self.mascot_proto = g.new_protocol(img, ratatui::layout::Size::new(brand::WIDTH, view::MASCOT_ROWS)).ok();
        }
        // O download pedido pela interface começa aqui: a thread é da `App`, o estado só guarda o canal.
        let job = std::mem::replace(&mut self.state.skill_job, SkillJob::Idle);
        self.state.skill_job = match job {
            SkillJob::Queued(spec) => {
                let (tx, rx) = mpsc::channel();
                thread::spawn(move || {
                    let _ = tx.send(skill_install::stage(&spec));
                });
                SkillJob::Running(rx)
            }
            other => other,
        };
    }

    // Espera até `wait` por uma tecla, mouse, redimensionamento ou evento do agente; marca `dirty` se algo chegou.
    // Devolve `true` quando a tecla pediu para sair do laço (`/exit`, `/restart-dev`).
    fn wait_and_handle(&mut self, wait: Duration, dirty: &mut bool) -> Result<bool, String> {
        if event::poll(wait).map_err(|e| e.to_string())? {
            *dirty = true;
            match event::read().map_err(|e| e.to_string())? {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if self.state.on_key(key).map_err(|e| e.to_string())? {
                        return Ok(true);
                    }
                }
                Event::Resize(width, _) => self.state.width = width,
                Event::Mouse(mouse) => self.state.on_mouse(mouse),
                Event::FocusGained => self.state.focused = Some(true),
                Event::FocusLost => self.state.focused = Some(false),
                Event::Paste(text) if self.state.work.as_ref().is_none_or(|w| w.approval.is_none()) => {
                    self.state.editor.insert_str(text.replace("\r\n", "\n").replace('\r', "\n"));
                }
                // Redimensionar não precisa de nada: o próximo desenho usa a nova largura e reflui a conversa.
                _ => {}
            }
        }
        if self.state.drain_events()? {
            *dirty = true;
        }
        Ok(false)
    }

}

#[cfg(test)]
mod tests;
