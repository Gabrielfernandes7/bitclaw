//! Estado da interface que não toca o terminal nem as threads: a conversa, os painéis, o turno, os avisos.
//! `App` (em mod.rs) guarda isto e acrescenta o que é de execução (terminal, canais, threads).

use super::*;
use ratatui_textarea::CursorMove;

pub(super) struct AppState {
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
    pub(super) fn new(settings: Settings, mood: brand::Mood) -> Self {
        AppState {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tui::tests::settings;
    use bitclaw::skills::Skill;

    // Estado de teste: sem terminal, sem threads. Tudo o que estes testes exercitam é o modelo.
    fn state() -> AppState {
        AppState::new(settings(false), brand::opening_mood())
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
}
