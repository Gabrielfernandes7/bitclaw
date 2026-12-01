//! Estado da interface que não toca o terminal nem as threads: a conversa, os painéis, o turno, os avisos.
//! `App` (em mod.rs) guarda isto e acrescenta o que é de execução (terminal, canais, threads).

use super::*;
use ratatui_textarea::CursorMove;
use super::print::{clip_line, harness_note, mark_reply, receipt};
use super::theme::*;
use bitclaw::agent::{INTERRUPTED, TurnReport};
use bitclaw::tools::Preview;

// O download de uma skill (`/skill install`). A `App` cria a thread: o estado só diz o que pediu.
pub(super) enum SkillJob {
    Idle,
    // Pedido, ainda sem thread: a `App` o inicia na próxima passagem.
    Queued(skill_install::Spec),
    // Em andamento: o resultado chega por este canal.
    Running(std::sync::mpsc::Receiver<Result<skill_install::Staged, String>>),
}

// O que o estado pede à execução (`App`): comandos para o worker e a flag de cancelamento. A `App` esvazia
// a fila depois de cada evento. O cancelamento sai primeiro: `submit` o desliga antes de mandar a tarefa.
#[derive(Default)]
pub(super) struct Outbox {
    pub(super) commands: Vec<Command>,
    pub(super) cancel: Option<bool>,
}

pub(super) struct AppState {
    // Eventos do worker (o turno, os passos, as aprovações), lidos a cada passagem do laço.
    pub(super) events: std::sync::mpsc::Receiver<UiEvent>,
    // Download de skill em andamento, na fila ou nenhum.
    pub(super) skill_job: SkillJob,
    // Pedidos à execução: ver `Outbox`.
    pub(super) outbox: Outbox,
    // Largura da tela, para quebrar o texto que vai para a conversa. A `App` a atualiza antes de cada desenho.
    pub(super) width: u16,
    pub(super) editor: TextArea<'static>,
    pub(super) work: Option<Work>,
    pub(super) usage: Option<Usage>,
    pub(super) settings: Settings,
    // Item escolhido no menu de comandos.
    pub(super) menu_index: usize,
    // A conversa, a rolagem e a seleção.
    pub(super) transcript: Transcript,
    // Onde a conversa foi desenhada da última vez, para saber o que o mouse clicou.
    pub(super) chat_area: Rect,
    // Arrastando para selecionar: o botão foi apertado dentro da conversa e ainda não soltou.
    pub(super) dragging: bool,
    // Aviso curto no rodapé (ex.: "copiado") e quando apareceu.
    pub(super) flash: Option<(Instant, String)>,
    // A saudação do mascote está rodando no topo da conversa. Termina sozinha, ou na primeira tecla.
    pub(super) greeting: bool,
    pub(super) history: History,
    // Painel de skills aberto, se houver.
    pub(super) picker: Option<Picker>,
    // Painel de modelos aberto, se houver.
    pub(super) model_picker: Option<ModelPicker>,
    // Painel de esforço aberto, se houver.
    pub(super) effort_panel: Option<EffortPanel>,
    // Paleta de comandos (`ctrl+k`) aberta, se houver.
    pub(super) palette: Option<CommandPalette>,
    // O número do mascote em andamento (a saudação de abertura).
    pub(super) play: Option<(Instant, brand::Mood)>,
    // `Esc` fechou as sugestões de `@`; voltam ao digitar de novo.
    pub(super) mention_off: bool,
    // Painel `/status`, se estiver aberto.
    pub(super) status_panel: Option<StatusPanel>,
    // Turnos, passos e tempo da sessão, mostrados no painel `/status`.
    pub(super) stats: SessionStats,
    // Chamadas seguidas da mesma ferramenta, ainda sem ir para a conversa (viram um bloco só).
    pub(super) group: Option<steps::Group>,
    // O que fazer ao sair da interface (`/restart-dev`, `/welcome-dev`, `/openrouter`); ver `Next`.
    pub(super) next: Next,
    pub(super) skill_pending: Option<Staged>,
    // Avisos fora da janela (`/notify`, `BITCLAW_NOTIFY=1`) e se o terminal está em foco. `None`: o
    // terminal ainda não disse (ou não informa foco), e o aviso sai, já que foi pedido.
    pub(super) notify: bool,
    pub(super) focused: Option<bool>,
}

// O que a paleta pediu que a interface fizesse além de mudar o estado. Hoje: rodar um comando.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PaletteEffect {
    None,
    // Roda o comando (como se tivesse sido digitado). Precisa do worker, então a `App` executa.
    Submit(&'static str),
}

// O que uma tecla fez numa decisão pendente.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    // Não havia decisão pendente: a tecla segue o caminho normal.
    Pass,
    // A resposta foi enviada (aprovar ou recusar).
    Replied,
    // Ctrl+C: recusou e pediu para cancelar o turno.
    Cancelled,
    // Tecla que não responde: a decisão continua pendente.
    Held,
}

impl AppState {
    // Estado inicial da interface, logo depois de abrir. `mood` é o número do mascote da abertura.
    pub(super) fn new(settings: Settings, mood: brand::Mood, events: std::sync::mpsc::Receiver<UiEvent>) -> Self {
        AppState {
            events,
            skill_job: SkillJob::Idle,
            editor: new_editor(),
            work: None,
            usage: None,
            settings,
            menu_index: 0,
            transcript: Transcript::default(),
            chat_area: Rect::default(),
            dragging: false,
            flash: None,
            greeting: false,
            history: History::default(),
            picker: None,
            model_picker: None,
            effort_panel: None,
            palette: None,
            // Ao abrir, o mascote faz um dos números, sorteado a cada abertura.
            play: Some((Instant::now(), mood)),
            mention_off: false,
            status_panel: None,
            stats: SessionStats::new(),
            group: None,
            next: Next::Quit,
            skill_pending: None,
            notify: std::env::var("BITCLAW_NOTIFY").is_ok_and(|v| !v.is_empty() && v != "0"),
            focused: None,
            outbox: Outbox::default(),
            width: 80,
        }
    }

    // Troca a menção pela sugestão escolhida e deixa o cursor depois dela.
    pub(super) fn accept_mention(&mut self, m: &Mention, chosen: usize) {
        let ratatui_textarea::DataCursor(row, col) = self.editor.cursor();
        let mut lines: Vec<String> = self.editor.lines().to_vec();
        let (line, new_col) = mention::apply(&lines[row], m.start, col, &m.entries[chosen]);
        lines[row] = line;
        self.editor = new_editor();
        self.editor.insert_str(lines.join("\n"));
        self.editor.move_cursor(CursorMove::Jump(row as u16, new_col as u16));
        self.menu_index = 0;
    }

    // `/clear`: apaga a tela e o scrollback e recomeça com o cabeçalho, como no Claude Code.
    pub(super) fn active_model(&self) -> ModelInfo {
        locked(&self.settings.model).clone()
    }

    // Aviso fora da janela: só com `/notify` ligado e o terminal sem foco. Não move o cursor nem desenha
    // nada, então pode sair no meio da tela da ratatui.
    pub(super) fn alert(&self, text: &str) {
        if !self.notify || self.focused == Some(true) {
            return;
        }
        use std::io::Write;
        let program = std::env::var("TERM_PROGRAM").ok();
        let mut out = io::stdout();
        let _ = out.write_all(alert_sequence(program.as_deref(), text).as_bytes());
        let _ = out.flush();
    }

    // Copia o que está selecionado e avisa no rodapé. Um clique sem arrastar só limpa a seleção.
    pub(super) fn copy_selection(&mut self) {
        match self.transcript.selected_text() {
            Some(text) => {
                let how = clipboard::copy(&text);
                self.flash = Some((Instant::now(), format!("{how} · {} caracteres", text.chars().count())));
            }
            None => self.transcript.selection = None,
        }
    }

    // `/effort`: sem argumento abre o painel deslizante com os níveis deste modelo; com um, valida e aplica.
    pub(super) fn effort_command(&mut self, arg: &str) -> io::Result<()> {
        let model = self.active_model();
        if arg.is_empty() {
            let current = *locked(&self.settings.effort);
            self.effort_panel = Some(EffortPanel::new(model.capabilities.supported_efforts(), current));
            return Ok(());
        }
        let text = match model.capabilities.parse_for(arg) {
            Ok(effort) => {
                *locked(&self.settings.effort) = effort;
                format!("esforço: {}", effort.as_str())
            }
            Err(msg) => msg.to_string(),
        };
        self.print(vec![note(&text), Line::default()])
    }

    // Teclas do painel de esforço. ←/→ mudam o nível, Enter aplica (pelo mesmo caminho do `/effort <nível>`) e Esc fecha.
    pub(super) fn effort_panel_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(p) = self.effort_panel.as_mut() else { return Ok(false) };
        let chosen = p.chosen();
        match key.code {
            KeyCode::Esc => self.effort_panel = None,
            KeyCode::Char('c') if ctrl => self.effort_panel = None,
            KeyCode::Left => p.step(false),
            KeyCode::Right => p.step(true),
            KeyCode::Enter => {
                self.effort_panel = None;
                if let Some(effort) = chosen {
                    self.effort_command(effort.as_str())?;
                }
            }
            _ => {}
        }
        Ok(false)
    }

    // `ctrl+n`/`ctrl+p`: rola a conversa até o próximo ou o anterior bloco de alteração e diz no rodapé
    // qual é. Vale com uma decisão pendente, para rever a prévia antes de responder.
    pub(super) fn jump_to_change(&mut self, forward: bool) {
        let height = usize::from(self.chat_area.height);
        let text = match self.transcript.jump(forward, height) {
            Some((at, total)) => format!("alteração {at} de {total}"),
            None if !self.transcript.has_changes() => "nenhuma alteração na conversa".to_string(),
            None if forward => "nenhuma alteração adiante".to_string(),
            None => "nenhuma alteração antes desta".to_string(),
        };
        self.flash = Some((Instant::now(), text));
    }

    // Sai da interface para `next`; o `run` faz a ação depois. Não sai com uma tarefa em andamento.
    pub(super) fn leave_for(&mut self, next: Next) -> io::Result<bool> {
        if self.work.is_some() {
            self.print(vec![note("espere a tarefa terminar para sair."), Line::default()])?;
            return Ok(false);
        }
        self.next = next;
        Ok(true)
    }

    // A menção `@` sob o cursor e as sugestões para ela. `None` se não há menção, se `Esc` a fechou
    // ou se o agente está trabalhando.
    pub(super) fn mention_matches(&self) -> Option<Mention> {
        if self.work.is_some() || self.mention_off {
            return None;
        }
        let ratatui_textarea::DataCursor(row, col) = self.editor.cursor();
        let (start, token) = mention::token_at(self.editor.lines().get(row)?, col)?;
        let entries = mention::suggest(&self.settings.root, &token);
        (!entries.is_empty()).then_some(Mention { start, entries })
    }

    // Comandos que combinam com o que está sendo digitado. Só aparecem com o editor ocioso e
    // uma única palavra começando por `/`.
    pub(super) fn menu_matches(&self) -> Vec<&'static Cmd> {
        let lines = self.editor.lines();
        match lines {
            // Comando recuperado do histórico: sem menu, para ↑ e ↓ seguirem no histórico.
            [line] if self.work.is_none() && !self.history.browsing() && line.starts_with('/') && !line.contains(char::is_whitespace) => {
                commands::visible().filter(|c| c.starts_with(line)).collect()
            }
            _ => Vec::new(),
        }
    }

    // `/model show [nome]`: ficha do modelo pedido, ou do ativo se não vier nome.
    pub(super) fn model_show(&mut self, name: Option<&str>) -> io::Result<()> {
        let active = self.active_model();
        let model = match name {
            None => active.clone(),
            Some(n) => match self.settings.catalog.find(n) {
                Ok(Some(m)) => m,
                Ok(None) => return self.print(vec![note(&format!("modelo não instalado: {n}. Veja /model.")), Line::default()]),
                Err(e) => return self.print(vec![note(&format!("não consegui consultar os modelos: {e}")), Line::default()]),
            },
        };
        let mut lines = model_card(&model, model.id == active.id);
        lines.push(Line::default());
        self.print(lines)
    }

    // `/notify [on|off]`: liga, desliga ou alterna os avisos fora da janela, só nesta sessão.
    // `BITCLAW_NOTIFY=1` os deixa ligados desde a abertura.
    pub(super) fn notify_command(&mut self, arg: &str) -> io::Result<()> {
        self.notify = match arg {
            "" => !self.notify,
            "on" | "ligar" | "sim" => true,
            "off" | "desligar" | "não" | "nao" => false,
            _ => return self.print(vec![note("uso: /notify [on|off]"), Line::default()]),
        };
        let text = if self.notify {
            "avisos ligados: com a janela fora de foco, aprovação pendente e fim de tarefa avisam pelo terminal \
             (notificação no iTerm2, WezTerm, Ghostty e kitty; sino no Terminal.app). BITCLAW_NOTIFY=1 liga desde a abertura."
        } else {
            "avisos desligados."
        };
        self.print(vec![note(text), Line::default()])
    }

    // Roda da mouse rola a conversa; arrastar nela seleciona e, ao soltar, copia.
    pub(super) fn on_mouse(&mut self, ev: MouseEvent) {
        let chat = self.chat_area;
        let height = usize::from(chat.height);
        match ev.kind {
            MouseEventKind::ScrollUp => self.transcript.scroll(3, height),
            MouseEventKind::ScrollDown => self.transcript.scroll(-3, height),
            MouseEventKind::Down(MouseButton::Left) => {
                let inside = ev.row >= chat.y && ev.row < chat.y + chat.height && ev.column >= chat.x;
                self.transcript.selection = None;
                // Clique no cabeçalho de um bloco de passos abre ou fecha os comandos.
                let row = self.point_at(ev.column, ev.row).row;
                if inside && self.transcript.toggle_at_row(row) {
                    self.dragging = false;
                    return;
                }
                self.dragging = inside;
                if inside {
                    let p = self.point_at(ev.column, ev.row);
                    self.transcript.selection = Some(Selection { anchor: p, head: p });
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging => {
                // Arrastar além da borda rola a conversa, para selecionar mais do que cabe na tela.
                if ev.row < chat.y {
                    self.transcript.scroll(1, height);
                } else if ev.row >= chat.y + chat.height {
                    self.transcript.scroll(-1, height);
                }
                let row = ev.row.clamp(chat.y, (chat.y + chat.height).saturating_sub(1));
                let p = self.point_at(ev.column, row);
                if let Some(sel) = &mut self.transcript.selection {
                    sel.head = p;
                }
            }
            MouseEventKind::Up(MouseButton::Left) if self.dragging => {
                self.dragging = false;
                self.copy_selection();
            }
            _ => {}
        }
    }

    // Teclas do painel de skills. Devolve `true` para sair (o painel nunca sai do programa).
    // Teclas da paleta (`ctrl+k`). Mexe só no estado; o que precisa do worker volta como `PaletteEffect`.
    pub(super) fn palette_input(&mut self, key: KeyEvent) -> PaletteEffect {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(p) = self.palette.as_mut() else { return PaletteEffect::None };
        let last = palette_rows(p).len().saturating_sub(1);
        let chosen = p.chosen();
        match key.code {
            KeyCode::Esc => self.palette = None,
            KeyCode::Char('c' | 'k') if ctrl => self.palette = None,
            KeyCode::Up => p.index = p.index.saturating_sub(1),
            KeyCode::Down => p.index = (p.index + 1).min(last),
            KeyCode::Backspace => {
                p.query.pop();
                p.index = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                p.query.push(c);
                p.index = 0;
            }
            KeyCode::Tab => {
                if let Some(Action::Command(name)) = chosen {
                    self.palette = None;
                    self.editor = new_editor();
                    self.editor.insert_str(if ARG_COMMANDS.contains(&name) { format!("{name} ") } else { name.to_string() });
                }
            }
            KeyCode::Enter => {
                self.palette = None;
                match chosen {
                    Some(Action::Command(name)) => return PaletteEffect::Submit(name),
                    Some(Action::Jump(forward)) => self.jump_to_change(forward),
                    Some(Action::ToggleSteps) => {
                        self.transcript.toggle_last();
                    }
                    Some(Action::End) => self.transcript.scroll_to_end(),
                    None => {}
                }
            }
            _ => {}
        }
        PaletteEffect::None
    }

    // Manda um comando ao worker (na próxima passagem da `App`).
    pub(super) fn send(&mut self, command: Command) {
        self.outbox.commands.push(command);
    }

    // Liga ou desliga o cancelamento do turno (na próxima passagem da `App`).
    pub(super) fn set_cancel(&mut self, on: bool) {
        self.outbox.cancel = Some(on);
    }

    // Teclas de uma decisão pendente (executar um script, alterar um arquivo). `s` aprova; `a` aprova o resto do
    // turno quando a decisão permite; `n`, Esc e Enter recusam; Ctrl+C recusa e marca o turno para cancelar. Outras
    // teclas são engolidas e a decisão continua pendente.
    pub(super) fn approval_key(&mut self, key: KeyEvent) -> Decision {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(work) = self.work.as_mut() else { return Decision::Pass };
        let Some(reply) = work.approval.take() else { return Decision::Pass };
        match key.code {
            KeyCode::Char('s' | 'S' | 'y' | 'Y') if !ctrl => {
                let _ = reply.send(true);
                Decision::Replied
            }
            KeyCode::Char('a' | 'A') if !ctrl && work.approval_batchable => {
                work.approve_all = true;
                let _ = reply.send(true);
                Decision::Replied
            }
            KeyCode::Char('c') if ctrl => {
                work.cancelling = true;
                let _ = reply.send(false);
                Decision::Cancelled
            }
            KeyCode::Char('n' | 'N') | KeyCode::Esc | KeyCode::Enter => {
                let _ = reply.send(false);
                Decision::Replied
            }
            _ => {
                work.approval = Some(reply);
                Decision::Held
            }
        }
    }

    pub(super) fn picker_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(p) = self.picker.as_ref() else { return Ok(false) };
        let rows = picker_rows(&self.settings.skills, p);
        let selected = rows.get(p.index).map(|&i| self.settings.skills[i].name.clone());
        let last = rows.len().saturating_sub(1);
        let Some(p) = self.picker.as_mut() else { return Ok(false) };
        match key.code {
            KeyCode::Esc | KeyCode::Enter => self.picker = None,
            KeyCode::Char('c') if ctrl => self.picker = None,
            KeyCode::Up => p.index = p.index.saturating_sub(1),
            KeyCode::Down => p.index = (p.index + 1).min(last),
            KeyCode::Tab => {
                p.by_name = !p.by_name;
                p.index = 0;
            }
            KeyCode::Backspace => {
                p.query.pop();
                p.index = 0;
            }
            KeyCode::Char(' ') => {
                if let Some(name) = selected {
                    let mut off = self.settings.skills_off.lock().unwrap_or_else(|e| e.into_inner());
                    if !off.remove(&name) {
                        off.insert(name);
                    }
                }
            }
            KeyCode::Char(c) if !ctrl => {
                p.query.push(c);
                p.index = 0;
            }
            _ => {}
        }
        Ok(false)
    }

    // A posição na conversa sob a célula (`col`, `row`) da tela.
    pub(super) fn point_at(&self, col: u16, row: u16) -> Point {
        let first = self.transcript.first_visible(usize::from(self.chat_area.height));
        Point { row: first + usize::from(row.saturating_sub(self.chat_area.y)), col: usize::from(col.saturating_sub(self.chat_area.x)) }
    }

    // Acrescenta linhas à conversa. Elas são quebradas na largura da janela na hora de desenhar, então
    // redimensionar reflui o texto em vez de cortá-lo.
    pub(super) fn print(&mut self, lines: Vec<Line<'static>>) -> io::Result<()> {
        self.transcript.push(lines);
        Ok(())
    }

    // `/restart-dev`: recompila e, se deu certo, sai para o `run` reabrir o binário novo. Se a compilação
    // falhar, mostra o fim da saída do compilador e continua na sessão atual. Devolve `true` para sair.
    pub(super) fn restart_dev_command(&mut self) -> io::Result<bool> {
        if self.work.is_some() {
            self.print(vec![note("espere a tarefa terminar para reiniciar."), Line::default()])?;
            return Ok(false);
        }
        self.print(vec![note("recompilando…")])?;
        match super::restart::build() {
            Ok(()) => {
                self.next = Next::Restart;
                Ok(true)
            }
            Err(msg) => {
                let mut lines: Vec<Line<'static>> = vec![Line::from(Span::styled("  a compilação falhou; continuo na versão atual:", fg(RED)))];
                lines.extend(msg.lines().map(note));
                lines.push(Line::default());
                self.print(lines)?;
                Ok(false)
            }
        }
    }

    // PageUp/PageDown rolam meia tela; Shift+↑/↓, uma linha; Ctrl+Home e Ctrl+End vão ao começo e ao fim;
    // Ctrl+N e Ctrl+P pulam entre as alterações.
    // Devolve `true` se a tecla era de rolagem.
    pub(super) fn scroll_key(&mut self, key: KeyEvent) -> bool {
        let height = usize::from(self.chat_area.height);
        let page = (height / 2).max(1) as isize;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::PageUp => self.transcript.scroll(page, height),
            KeyCode::PageDown => self.transcript.scroll(-page, height),
            KeyCode::Up if shift => self.transcript.scroll(1, height),
            KeyCode::Down if shift => self.transcript.scroll(-1, height),
            KeyCode::Home if ctrl => self.transcript.scroll(isize::MAX / 2, height),
            KeyCode::End if ctrl => self.transcript.scroll_to_end(),
            KeyCode::Char('o') if ctrl => {
                self.transcript.toggle_last();
            }
            KeyCode::Char(c @ ('n' | 'p')) if ctrl => self.jump_to_change(c == 'n'),
            _ => return false,
        }
        true
    }

    // Teclas do painel `/status`: ←/→ trocam de aba, Esc, Enter ou Ctrl+C fecham.
    pub(super) fn status_panel_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(panel) = self.status_panel.as_mut() else { return Ok(false) };
        match key.code {
            KeyCode::Esc | KeyCode::Enter => self.status_panel = None,
            KeyCode::Char('c') if ctrl => self.status_panel = None,
            KeyCode::Right | KeyCode::Tab => panel.step(false),
            KeyCode::Left | KeyCode::BackTab => panel.step(true),
            _ => {}
        }
        Ok(false)
    }

    // `/temp`: sem argumento mostra a temperatura e o que ela muda; com um valor (ou `reset`), troca.
    pub(super) fn temperature_command(&mut self, arg: &str) -> io::Result<()> {
        let default = self.settings.default_options.temperature;
        let current = locked(&self.settings.options).temperature;
        let target = match parse_temperature(arg) {
            Err(e) => return self.print(vec![note(&e), Line::default()]),
            Ok(Setting::Show) => {
                let mut lines = vec![
                    note(&format!("temperatura {current} · padrão {default}")),
                    note("troque com /temp <0 a 2> e volte ao padrão com /temp reset."),
                ];
                lines.extend(brand::TEMPERATURE_NOTES.iter().map(|t| note(&format!("• {t}"))));
                lines.push(Line::default());
                return self.print(lines);
            }
            Ok(Setting::Reset) => default,
            Ok(Setting::Set(t)) => t,
        };
        locked(&self.settings.options).temperature = target;
        self.print(vec![note(&format!("temperatura {target} · {}", temperature_effect(target))), Line::default()])
    }
}

impl AppState {
    // `/context`: sem argumento mostra a janela e o que muda ao mexer nela; com um valor (ou `reset`), troca.
    pub(super) fn context_command(&mut self, arg: &str) -> io::Result<()> {
        let default = self.settings.default_options.num_ctx as usize;
        let current = locked(&self.settings.options).num_ctx as usize;
        let max = self.active_model().capabilities.context_window;
        let target = match parse_context(arg) {
            Err(e) => return self.print(vec![note(&e), Line::default()]),
            Ok(Setting::Show) => {
                let limit = max.map_or(String::new(), |m| format!(" · máximo do modelo {m}"));
                let mut lines = vec![
                    note(&format!("contexto {current} tokens · padrão {default}{limit}")),
                    note("troque com /context <tokens> (16384 ou 16k) e volte ao padrão com /context reset."),
                    note(brand::CONTEXT_RAISE_HEAD),
                ];
                lines.extend(brand::CONTEXT_COSTS.iter().map(|t| note(&format!("• {t}"))));
                lines.push(Line::default());
                return self.print(lines);
            }
            Ok(Setting::Reset) => default,
            Ok(Setting::Set(n)) => n,
        };
        if self.work.is_some() {
            return self.print(vec![note("espere a tarefa terminar para mudar o contexto."), Line::default()]);
        }
        if let Some(m) = max.filter(|&m| target > m) {
            return self.print(vec![note(&format!("este modelo aceita no máximo {m} tokens.")), Line::default()]);
        }
        if target == current {
            return self.print(vec![note(&format!("o contexto já está em {current} tokens.")), Line::default()]);
        }
        self.send(Command::SetContext(target));
        let mut lines = if target > current {
            let mut lines = self.warning(brand::CONTEXT_RAISE_HEAD)?;
            lines.extend(brand::CONTEXT_COSTS.iter().map(|t| note(&format!("• {t}"))));
            lines
        } else {
            self.warning(brand::CONTEXT_LOWER)?
        };
        lines.push(Line::default());
        self.print(lines)
    }

    // Imprime o bloco de passos que estiver aberto, se houver, e o fecha.
    pub(super) fn flush_group(&mut self) -> Result<(), String> {
        let Some(group) = self.group.take() else { return Ok(()) };
        let width = self.width().map_err(|e| e.to_string())?;
        let (closed, open, detail) = group.parts(width);
        self.transcript.push_fold(closed, open, detail);
        Ok(())
    }

    // `/init`: o agente monta o rascunho e pede aprovação; a prévia aparece como as outras edições.
    pub(super) fn init_command(&mut self) -> io::Result<()> {
        if self.work.is_some() {
            return self.print(vec![note("espere a tarefa terminar para criar o AGENTS.md."), Line::default()]);
        }
        self.set_cancel(false);
        self.send(Command::Init);
        self.work = Some(Work::new("montando AGENTS.md"));
        Ok(())
    }

    pub(super) fn interrupt(&mut self) {
        if let Some(work) = &mut self.work {
            work.cancelling = true;
            self.set_cancel(true);
        }
    }

    // `/model`: sem argumento abre o painel; com um id, troca direto. A troca espera a tarefa atual.
    pub(super) fn model_command(&mut self, arg: &str) -> io::Result<()> {
        let action = parse_model_arg(arg);
        if let ModelAction::Show(name) = &action {
            return self.model_show(name.as_deref());
        }
        if self.work.is_some() {
            return self.print(vec![note("espere a tarefa terminar para trocar de modelo."), Line::default()]);
        }
        if let ModelAction::Load(name) = &action {
            return match self.settings.catalog.find(name) {
                Ok(Some(model)) => {
                    self.switch_model(model);
                    Ok(())
                }
                Ok(None) => self.print(vec![note(&format!("modelo não instalado: {name}. Veja /model.")), Line::default()]),
                Err(e) => self.print(vec![note(&format!("não consegui consultar os modelos: {e}")), Line::default()]),
            };
        }
        match self.settings.catalog.list() {
            Ok(models) if models.is_empty() => {
                self.print(vec![note("nenhum modelo disponível neste provedor (no Ollama, instale com: ollama pull <modelo>)"), Line::default()])
            }
            Ok(models) => {
                self.model_picker = Some(ModelPicker { query: String::new(), index: 0, models });
                Ok(())
            }
            Err(e) => self.print(vec![note(&format!("não consegui listar os modelos: {e}")), Line::default()]),
        }
    }

    // Teclas do painel de modelos. Enter escolhe e fecha; Esc fecha sem trocar. Devolve `true` para sair (nunca sai).
    pub(super) fn model_picker_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(mp) = self.model_picker.as_mut() else { return Ok(false) };
        let rows = model_rows(mp);
        let last = rows.len().saturating_sub(1);
        let chosen = rows.get(mp.index).map(|&i| mp.models[i].clone());
        match key.code {
            KeyCode::Esc => self.model_picker = None,
            KeyCode::Char('c') if ctrl => self.model_picker = None,
            KeyCode::Enter => {
                self.model_picker = None;
                if let Some(model) = chosen {
                    self.switch_model(model);
                }
            }
            KeyCode::Up => mp.index = mp.index.saturating_sub(1),
            KeyCode::Down => mp.index = (mp.index + 1).min(last),
            KeyCode::Backspace => {
                mp.query.pop();
                mp.index = 0;
            }
            KeyCode::Char(c) if !ctrl => {
                mp.query.push(c);
                mp.index = 0;
            }
            _ => {}
        }
        Ok(false)
    }

    // `/plan [on|off]`: liga, desliga ou alterna o modo Plan. Vale já no próximo passo do agente.
    pub(super) fn plan_command(&mut self, arg: &str) -> io::Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        let now = self.settings.plan.load(Relaxed);
        let next = match arg {
            "" => !now,
            "on" | "ligar" | "sim" => true,
            "off" | "desligar" | "não" | "nao" => false,
            _ => return self.print(vec![note("uso: /plan [on|off]"), Line::default()]),
        };
        if self.work.is_some() {
            return self.print(vec![note("espere a tarefa terminar para mudar o modo Plan."), Line::default()]);
        }
        self.settings.plan.store(next, Relaxed);
        self.send(Command::Plan(next));
        let text = if next {
            "modo Plan ligado: só leitura. Nada é editado, criado, removido nem executado. /plan desliga."
        } else {
            "modo Plan desligado: as ferramentas de alteração voltaram."
        };
        self.print(vec![note(text), Line::default()])
    }

    // A abertura, no topo da conversa: o mascote com o nome, o projeto e o modelo ao lado, e depois o
    // que não cabe ali (skills, pastas ignoradas) e os avisos de partida.
    pub(super) fn print_header(&mut self) -> io::Result<()> {
        let width = self.width;
        let idle = view::Mascot { mood: brand::Mood::Idle, ms: 0 };
        let (banner, _) = view::banner_lines(&self.settings, &self.stats, idle, width);
        let mut lines: Vec<Line<'static>> = banner.into_iter().map(|l| clip_line(l, usize::from(width))).collect();
        for extra in self.settings.info.iter().skip(view::INFO_ROWS - 1) {
            lines.push(note(extra));
        }
        if self.settings.auto_yes {
            lines.push(aviso_line("--yes ativo: edições serão aplicadas sem confirmação; executar scripts continua pedindo"));
        }
        if !locked(&self.settings.effort).is_off() {
            lines.extend(self.warning(brand::THINK_WARNING)?);
        }
        lines.push(Line::default());
        self.print(lines)
    }

    // Prévia de uma alteração, com diff colorido (e o trecho que mudou em cada linha), antes de pedir a
    // decisão. Cada bloco de alteração fica marcado na conversa, para `ctrl+n`/`ctrl+p` pularem entre eles.
    pub(super) fn print_preview(&mut self, preview: &Preview, runs: bool) -> io::Result<()> {
        let width = self.width()?.saturating_sub(4).max(10);
        let (lines, hunks) = diff::preview_lines(preview, width, runs);
        self.transcript.push_marked(lines, &hunks);
        Ok(())
    }

    // Raciocínio do modelo: texto cinza e recuado, limitado a algumas linhas para não tomar a conversa.
    pub(super) fn print_reasoning(&mut self, text: &str) -> io::Result<()> {
        const MAX_LINES: usize = 12;
        let width = self.width()?.saturating_sub(4).max(10);
        let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let mut lines = vec![Line::from(Span::styled("  raciocínio do modelo", bold(GRAY)))];
        for line in all.iter().take(MAX_LINES) {
            let cut: String = line.chars().take(width).collect();
            lines.push(Line::from(Span::styled(format!("  {cut}"), fg(GRAY))));
        }
        if all.len() > MAX_LINES {
            lines.push(note(&format!("… mais {} linhas de raciocínio", all.len() - MAX_LINES)));
        }
        lines.push(Line::default());
        self.print(lines)
    }

    // Relatório do turno: o que sobrou depois dos passos (que já apareceram ao vivo), o texto do modelo e avisos.
    pub(super) fn print_report(&mut self, report: &TurnReport) -> io::Result<()> {
        let width = self.width()?;
        let mut lines: Vec<Line<'static>> = Vec::new();
        for t in &report.trims {
            lines.push(note(&t.summary()));
        }
        if let Some(text) = harness_note(&report.stats) {
            lines.push(note(&text));
        }
        if std::env::var_os("BITCLAW_STATS").is_some() {
            lines.push(note(&report.stats.line()));
            let usage = report.tool_usage_line();
            if !usage.is_empty() {
                lines.push(note(&usage));
            }
        }
        let interrupted = report.error.as_deref() == Some(INTERRUPTED);
        if report.text.is_empty() {
            if !interrupted {
                lines.push(Line::default());
                lines.push(note("(sem resposta)"));
            }
        } else {
            lines.push(Line::default());
            lines.extend(mark_reply(markdown::render(&report.text, width, &palette())));
        }
        if let Some(e) = &report.error {
            lines.push(if interrupted {
                note("interrompido")
            } else {
                Line::from(Span::styled(format!("  interrompido: {e}"), fg(RED)))
            });
        }
        for w in &report.warnings {
            lines.push(aviso_line(w));
        }
        if let Some(text) = receipt(report) {
            lines.push(note(&text));
        }
        lines.push(Line::default());
        self.print(lines)
    }

    pub(super) fn switch_model(&mut self, model: ModelInfo) {
        self.send(Command::SwitchModel(model));
    }

    // `/think`: liga no padrão do modelo ou desliga. É um atalho de `/effort`.
    pub(super) fn think_command(&mut self) -> io::Result<()> {
        let model = self.active_model();
        if matches!(model.capabilities.reasoning, Reasoning::Unsupported) {
            return self.print(vec![note("este modelo não tem raciocínio configurável."), Line::default()]);
        }
        let next = model.capabilities.toggle_think(*locked(&self.settings.effort));
        *locked(&self.settings.effort) = next;
        if next.is_off() {
            return self.print(vec![note("thinking desligado."), Line::default()]);
        }
        let mut lines = self.warning(brand::THINK_WARNING)?;
        lines.push(Line::default());
        self.print(lines)
    }

    // Aviso em amarelo, quebrado na largura da janela.
    pub(super) fn warning(&mut self, text: &str) -> io::Result<Vec<Line<'static>>> {
        let width = self.width()?;
        Ok(markdown::plain(text, width, Span::styled("  aviso: ", bold(ORANGE)), fg(ORANGE), &palette()))
    }

    // Largura da tela, vinda do estado (a `App` a mantém em dia).
    pub(super) fn width(&self) -> io::Result<usize> {
        Ok(usize::from(self.width))
    }

    // Aplica os eventos que o agente mandou.
    // Devolve se algum evento foi aplicado (a tela precisa ser redesenhada).
    pub(super) fn drain_events(&mut self) -> Result<bool, String> {
        let mut any = false;
        loop {
            let event = match self.events.try_recv() {
                Ok(e) => e,
                Err(TryRecvError::Empty) => return Ok(any),
                Err(TryRecvError::Disconnected) => return Err("o agente parou inesperadamente".into()),
            };
            any = true;
            // Um bloco de passos fecha quando chega algo que não é mais um passo da mesma sequência.
            if !matches!(event, UiEvent::Activity(_) | UiEvent::Chunk { .. } | UiEvent::Usage(_) | UiEvent::Step { .. }) {
                self.flush_group()?;
            }
            match event {
                UiEvent::Activity(a) => {
                    if let Some(w) = &mut self.work {
                        // A fase mudou: o que estava sendo gerado ao vivo já foi para a conversa ou acabou.
                        w.thinking.clear();
                        w.answer.clear();
                        w.gen_since = None;
                        w.gen_chars = 0;
                        if !w.cancelling {
                            w.set_activity(a);
                        }
                    }
                }
                UiEvent::Chunk { thinking, text } => {
                    if let Some(w) = &mut self.work {
                        w.gen_since.get_or_insert_with(Instant::now);
                        w.gen_chars += text.chars().count();
                        if thinking { w.thinking.push_str(&text) } else { w.answer.push_str(&text) }
                    }
                }
                UiEvent::Usage(u) => self.usage = Some(u),
                UiEvent::Reasoning(text) => {
                    self.print_reasoning(&text).map_err(|e| e.to_string())?;
                }
                UiEvent::Tokens { prompt, output } => {
                    let sum = prompt.unwrap_or(0) + output.unwrap_or(0);
                    if let Some(w) = &mut self.work {
                        w.tokens += sum;
                    }
                    self.stats.tokens += sum;
                    if prompt.is_some() || output.is_some() {
                        let text = format!(
                            "↳ tokens: {} de entrada · {} de saída",
                            prompt.map_or("—".to_string(), |t| t.to_string()),
                            output.map_or("—".to_string(), |t| t.to_string()),
                        );
                        self.print(vec![note(&text)]).map_err(|e| e.to_string())?;
                    }
                }
                UiEvent::Step { name, args, result } => {
                    if let Some(w) = &mut self.work {
                        w.steps += 1;
                    }
                    self.stats.steps += 1;
                    match &mut self.group {
                        Some(g) if g.is(&name) => g.push(args, result),
                        _ => {
                            self.flush_group()?;
                            let mut g = steps::Group::new(&name);
                            g.push(args, result);
                            self.group = Some(g);
                        }
                    }
                }
                UiEvent::Approval { preview, reply, runs } => {
                    self.print_preview(&preview, runs).map_err(|e| e.to_string())?;
                    let batchable = !runs && preview.kind == bitclaw::tools::PreviewKind::Change;
                    match &mut self.work {
                        // `a` já foi dito neste turno: a edição passa, e a prévia acima mostra o que foi aplicado.
                        Some(w) if w.approve_all && batchable => {
                            let _ = reply.send(true);
                        }
                        Some(w) => {
                            w.approval = Some(reply);
                            w.approval_runs = runs;
                            w.approval_batchable = batchable;
                            self.alert(if runs { "BitClaw: um script espera aprovação" } else { "BitClaw: uma alteração espera aprovação" });
                        }
                        None => {
                            let _ = reply.send(false);
                        }
                    }
                }
                UiEvent::Done { result, usage } => {
                    self.usage = Some(usage);
                    self.work = None;
                    self.alert(if result.is_ok() { "BitClaw: tarefa concluída" } else { "BitClaw: a tarefa parou com erro" });
                    match result {
                        Ok(report) => self.print_report(&report),
                        Err(e) => self.print(vec![
                            Line::from(Span::styled(format!("  erro: {e}"), fg(RED))),
                            Line::default(),
                        ]),
                    }
                    .map_err(|e| e.to_string())?;
                }
                UiEvent::Notice(text) => {
                    self.print(vec![note(&text), Line::default()]).map_err(|e| e.to_string())?;
                }
                UiEvent::Notes(texts) => {
                    let mut lines: Vec<Line<'static>> = texts.iter().map(|t| note(t)).collect();
                    lines.push(Line::default());
                    self.print(lines).map_err(|e| e.to_string())?;
                }
                UiEvent::InitDone(result) => {
                    self.work = None;
                    let text = match result {
                        Ok(message) => message,
                        Err(e) => format!("erro: {e}"),
                    };
                    self.print(vec![note(&text), Line::default()]).map_err(|e| e.to_string())?;
                }
                UiEvent::Fatal(e) => return Err(e),
            }
        }
    }

    // Quando o download termina, mostra a prévia e guarda a skill até o usuário responder.
    pub(super) fn poll_skill_job(&mut self) -> io::Result<()> {
        let SkillJob::Running(rx) = &self.skill_job else { return Ok(()) };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err("o download terminou sem resposta".to_string()),
        };
        self.skill_job = SkillJob::Idle;
        let mut lines: Vec<Line<'static>> = match result {
            Ok(staged) => {
                let mut lines: Vec<Line<'static>> = skill_install::preview(&staged).iter().map(|l| note(l)).collect();
                lines.push(Line::from(Span::styled("  /skill yes instala · /skill no descarta", bold(YELLOW))));
                self.skill_pending = Some(staged);
                lines
            }
            Err(e) => vec![Line::from(Span::styled(format!("  {e}"), fg(RED)))],
        };
        lines.push(Line::default());
        self.print(lines)
    }

    // `/skill install <origem>` baixa e mostra a prévia; `/skill yes` instala; `/skill no` descarta.
    pub(super) fn skill_command(&mut self, arg: &str) -> io::Result<()> {
        let (sub, rest) = arg.split_once(char::is_whitespace).map_or((arg, ""), |(s, r)| (s, r.trim()));
        let lines = match sub {
            "install" | "instalar" => match skill_install::parse_args(rest) {
                _ if !matches!(self.skill_job, SkillJob::Idle) => vec![note("já estou baixando uma skill; espere terminar.")],
                Err(e) => vec![Line::from(Span::styled(format!("  {e}"), fg(YELLOW)))],
                Ok(spec) => {
                    self.skill_pending = None;
                    let shown = spec.url.clone();
                    self.skill_job = SkillJob::Queued(spec);
                    vec![note(&format!("baixando {shown}…"))]
                }
            },
            "yes" | "sim" | "y" => match self.skill_pending.take() {
                None => vec![note("nenhuma skill esperando aprovação. Use /skill install <origem>.")],
                Some(staged) => match skill_install::install(&staged, &self.settings.root) {
                    Ok(dest) => vec![
                        note(&format!("skill {} instalada em {}.", staged.skill.name, dest.display())),
                        note("ela aparece em /skills quando o BitClaw for aberto de novo."),
                    ],
                    Err(e) => vec![Line::from(Span::styled(format!("  não instalei: {e}"), fg(RED)))],
                },
            },
            "no" | "não" | "nao" | "n" => match self.skill_pending.take() {
                None => vec![note("nenhuma skill esperando aprovação.")],
                Some(staged) => vec![note(&format!("skill {} descartada; nada foi instalado.", staged.skill.name))],
            },
            _ => vec![note(skill_install::USAGE), note("depois: /skill yes para instalar ou /skill no para descartar.")],
        };
        let mut lines = lines;
        lines.push(Line::default());
        self.print(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tui::tests::settings;
    use bitclaw::skills::Skill;

    // Estado de teste: sem terminal, sem threads. Tudo o que estes testes exercitam é o modelo.
    fn state() -> AppState {
        AppState::new(settings(false), brand::opening_mood(), mpsc::channel().1)
    }

    #[test]
    fn a_slash_lists_the_commands_that_start_with_it() {
        let mut st = state();
        st.editor.insert_str("/mod");
        let menu = st.menu_matches();
        assert!(!menu.is_empty(), "um comando começa com /mod");
        assert!(menu.iter().all(|c| c.starts_with("/mod")), "só os que começam com /mod");
    }

    #[test]
    fn plain_text_opens_no_menu() {
        let mut st = state();
        st.editor.insert_str("liste os arquivos");
        assert!(st.menu_matches().is_empty());
    }

    #[test]
    fn no_menu_while_a_turn_is_running() {
        // Com o agente trabalhando, `/` no editor é só texto: o menu não aparece.
        let mut st = state();
        st.editor.insert_str("/model");
        st.work = Some(Work::new("pensando"));
        assert!(st.menu_matches().is_empty());
    }

    // --- roteiros de teclas: uma sequência de teclas e o que o estado guarda no fim ---

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    // Um turno com uma decisão pendente. `batchable` diz se `a` pode aprovar o resto do turno.
    fn pending(batchable: bool) -> (AppState, std::sync::mpsc::Receiver<bool>) {
        let mut st = state();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut w = Work::new("executando create_file a.txt");
        w.approval = Some(tx);
        w.approval_batchable = batchable;
        st.work = Some(w);
        (st, rx)
    }

    #[test]
    fn approving_with_s_sends_yes_and_clears_the_decision() {
        let (mut st, rx) = pending(true);
        assert_eq!(st.approval_key(key(KeyCode::Char('s'))), Decision::Replied);
        assert_eq!(rx.try_recv(), Ok(true));
        assert!(st.work.as_ref().unwrap().approval.is_none());
    }

    #[test]
    fn other_keys_keep_the_decision_pending() {
        let (mut st, rx) = pending(true);
        assert_eq!(st.approval_key(key(KeyCode::Char('x'))), Decision::Held);
        assert!(st.work.as_ref().unwrap().approval.is_some(), "a decisão continua pendente");
        assert!(rx.try_recv().is_err(), "nada foi enviado");
        assert_eq!(st.approval_key(key(KeyCode::Char('n'))), Decision::Replied);
        assert_eq!(rx.try_recv(), Ok(false));
    }

    #[test]
    fn a_approves_the_rest_of_the_turn_only_when_allowed() {
        let (mut st, rx) = pending(true);
        assert_eq!(st.approval_key(key(KeyCode::Char('a'))), Decision::Replied);
        assert_eq!(rx.try_recv(), Ok(true));
        assert!(st.work.as_ref().unwrap().approve_all, "as próximas edições passam");

        let (mut st, rx) = pending(false);
        assert_eq!(st.approval_key(key(KeyCode::Char('a'))), Decision::Held, "script e remoção não entram no lote");
        assert!(rx.try_recv().is_err());
        assert!(!st.work.as_ref().unwrap().approve_all);
    }

    #[test]
    fn ctrl_c_refuses_and_asks_the_turn_to_cancel() {
        let (mut st, rx) = pending(true);
        assert_eq!(st.approval_key(ctrl(KeyCode::Char('c'))), Decision::Cancelled);
        assert_eq!(rx.try_recv(), Ok(false));
        assert!(st.work.as_ref().unwrap().cancelling);
    }

    #[test]
    fn without_a_decision_the_key_is_not_consumed() {
        let mut st = state();
        assert_eq!(st.approval_key(key(KeyCode::Char('s'))), Decision::Pass);
    }

    #[test]
    fn the_picker_filters_as_you_type_and_closes_on_escape() {
        let mut st = state();
        st.picker = Some(Picker { query: String::new(), index: 0, by_name: false });
        for c in "rev".chars() {
            assert!(!st.picker_key(key(KeyCode::Char(c))).unwrap());
        }
        assert_eq!(st.picker.as_ref().unwrap().query, "rev");
        st.picker_key(key(KeyCode::Backspace)).unwrap();
        assert_eq!(st.picker.as_ref().unwrap().query, "re");
        st.picker_key(key(KeyCode::Esc)).unwrap();
        assert!(st.picker.is_none());
    }

    #[test]
    fn space_switches_the_selected_skill_off_and_back_on() {
        let mut st = state();
        st.settings.skills = vec![Skill { name: "revisar".into(), description: String::new(), dir: Default::default(), body: String::new(), files: vec![], builtin: false }];
        st.picker = Some(Picker { query: String::new(), index: 0, by_name: false });
        st.picker_key(key(KeyCode::Char(' '))).unwrap();
        assert!(st.settings.skills_off.lock().unwrap().contains("revisar"));
        st.picker_key(key(KeyCode::Char(' '))).unwrap();
        assert!(!st.settings.skills_off.lock().unwrap().contains("revisar"));
    }

    fn line_text(line: &Line<'_>) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn page_up_reads_older_lines_and_ctrl_end_goes_back_to_the_end() {
        let mut st = state();
        st.chat_area = Rect::new(0, 0, 40, 10);
        let lines: Vec<Line<'static>> = (0..80).map(|n| Line::from(format!("linha {n:02}"))).collect();
        st.transcript.push(lines);
        st.transcript.layout(40);
        st.transcript.scroll_to_end();
        let at_end = line_text(&st.transcript.visible(10)[0]);

        assert!(st.scroll_key(key(KeyCode::PageUp)));
        let up = line_text(&st.transcript.visible(10)[0]);
        assert_ne!(up, at_end, "PageUp mostra linhas mais antigas");

        assert!(st.scroll_key(ctrl(KeyCode::End)));
        assert_eq!(line_text(&st.transcript.visible(10)[0]), at_end, "Ctrl+End volta ao fim");
    }

    #[test]
    fn keys_that_are_not_scroll_keys_pass_through() {
        let mut st = state();
        assert!(!st.scroll_key(key(KeyCode::Char('a'))));
    }

    #[test]
    fn escape_closes_the_palette_without_running_anything() {
        let mut st = state();
        st.palette = Some(CommandPalette::new());
        assert_eq!(st.palette_input(key(KeyCode::Esc)), PaletteEffect::None);
        assert!(st.palette.is_none());
    }

    #[test]
    fn enter_on_a_filtered_command_asks_to_run_it_and_closes() {
        let mut st = state();
        st.palette = Some(CommandPalette::new());
        for c in "model".chars() {
            assert_eq!(st.palette_input(key(KeyCode::Char(c))), PaletteEffect::None);
        }
        let effect = st.palette_input(key(KeyCode::Enter));
        assert!(matches!(effect, PaletteEffect::Submit(name) if name.contains("model")), "{effect:?}");
        assert!(st.palette.is_none(), "a paleta fecha ao escolher");
    }

    #[test]
    fn the_outbox_holds_cancel_and_commands_for_the_runtime() {
        // O estado não fala com o worker: ele enfileira. A `App` entrega (cancelamento primeiro).
        let mut st = state();
        st.set_cancel(false);
        st.send(Command::Clear);
        assert_eq!(st.outbox.cancel, Some(false));
        assert!(matches!(st.outbox.commands.as_slice(), [Command::Clear]));
    }
}
