//! Entrada do usuário: teclas, painéis e comandos com `/`.

use super::*;
use super::state::{Decision, PaletteEffect};

impl App {

    // Teclas da paleta (`ctrl+k`). Enter faz a ação escolhida; Tab põe o comando no editor, para
    // completar o argumento; Esc fecha. Devolve `true` para sair (só se a ação for `/exit`).
    pub(super) fn palette_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        match self.palette_input(key) {
            PaletteEffect::None => Ok(false),
            PaletteEffect::Submit(name) => self.submit(name),
        }
    }

    // Trata uma tecla. Devolve `true` para sair.
    pub(super) fn on_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Qualquer tecla encerra a saudação: o mascote para antes de a conversa começar.
        self.finish_greeting()?;

        // Com algo selecionado na conversa, Ctrl+C copia (como num terminal) em vez de interromper ou sair.
        // Qualquer outra tecla desfaz a seleção e segue normalmente.
        if self.transcript.selection.is_some() {
            if ctrl && key.code == KeyCode::Char('c') {
                self.copy_selection();
                self.transcript.selection = None;
                return Ok(false);
            }
            self.transcript.selection = None;
        }

        // Rolagem da conversa pelo teclado: vale sempre, até com painel aberto ou decisão pendente.
        if self.scroll_key(key) {
            return Ok(false);
        }

        // Decisão pendente: só as teclas de resposta valem (ver `AppState::approval_key`).
        match self.approval_key(key) {
            Decision::Cancelled => {
                self.set_cancel(true);
                return Ok(false);
            }
            Decision::Replied | Decision::Held => return Ok(false),
            Decision::Pass => {}
        }

        // Painel de skills aberto: ele recebe todas as teclas, inclusive ↑/↓ (que, sem isso, iam para o histórico do editor).
        if self.effort_panel.is_some() {
            return self.effort_panel_key(key);
        }
        if self.model_picker.is_some() {
            return self.model_picker_key(key);
        }
        if self.picker.is_some() {
            return self.picker_key(key);
        }
        if self.status_panel.is_some() {
            return self.status_panel_key(key);
        }
        if self.palette.is_some() {
            return self.palette_key(key);
        }
        if ctrl && key.code == KeyCode::Char('k') {
            if self.work.is_some() {
                self.flash = Some((Instant::now(), "a paleta abre quando a tarefa terminar".to_string()));
            } else {
                self.palette = Some(CommandPalette::new());
            }
            return Ok(false);
        }

        // Sugestões de arquivo (`@`): ficam com ↑/↓, Tab, Enter e Esc enquanto aparecem.
        if let Some(m) = self.mention_matches() {
            let n = m.entries.len();
            let chosen = self.menu_index.min(n - 1);
            match key.code {
                KeyCode::Up => {
                    self.menu_index = (chosen + n - 1) % n;
                    return Ok(false);
                }
                KeyCode::Down => {
                    self.menu_index = (chosen + 1) % n;
                    return Ok(false);
                }
                KeyCode::Tab => {
                    self.accept_mention(&m, chosen);
                    return Ok(false);
                }
                KeyCode::Enter if !key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) => {
                    self.accept_mention(&m, chosen);
                    return Ok(false);
                }
                KeyCode::Esc => {
                    self.mention_off = true;
                    return Ok(false);
                }
                _ => {}
            }
        }

        let menu = self.menu_matches();
        if menu.is_empty() && self.work.is_none() {
            let row = self.editor.cursor().0;
            let last_row = self.editor.lines().len().saturating_sub(1);
            let recalled = match key.code {
                KeyCode::Up if row == 0 => {
                    let current = self.editor.lines().join("\n");
                    self.history.up(&current)
                }
                KeyCode::Down if row == last_row => self.history.down(),
                _ => None,
            };
            if let Some(text) = recalled {
                self.editor = new_editor();
                self.editor.insert_str(text);
                return Ok(false);
            }
        }
        if !menu.is_empty() {
            let n = menu.len();
            let chosen = self.menu_index.min(n - 1);
            match key.code {
                KeyCode::Up => {
                    self.menu_index = (chosen + n - 1) % n;
                    return Ok(false);
                }
                KeyCode::Down => {
                    self.menu_index = (chosen + 1) % n;
                    return Ok(false);
                }
                KeyCode::Tab => {
                    self.editor = new_editor();
                    self.editor.insert_str(menu[chosen].name);
                    self.menu_index = 0;
                    return Ok(false);
                }
                KeyCode::Enter if !key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) => {
                    return self.submit(menu[chosen].name);
                }
                KeyCode::Esc => {
                    self.editor = new_editor();
                    return Ok(false);
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Char('c') if ctrl => {
                if self.work.is_some() {
                    self.interrupt();
                } else if self.editor.is_empty() {
                    return Ok(true);
                } else {
                    self.editor = new_editor();
                }
            }
            KeyCode::Char('d') if ctrl && self.editor.is_empty() => return Ok(true),
            KeyCode::Esc => self.interrupt(),
            KeyCode::Char('j') if ctrl => self.editor.insert_newline(),
            KeyCode::Enter if key.modifiers.intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) => {
                self.editor.insert_newline()
            }
            KeyCode::Enter => {
                if self.work.is_none() {
                    let text = self.editor.lines().join("\n").trim().to_string();
                    if !text.is_empty() {
                        return self.submit(&text);
                    }
                }
            }
            _ => {
                self.editor.input(key);
                self.menu_index = 0;
                self.mention_off = false;
                self.history.edited();
            }
        }
        Ok(false)
    }

    // Envia o texto do editor: comando `/` ou tarefa para o agente. Devolve `true` para sair.
    pub(super) fn submit(&mut self, text: &str) -> io::Result<bool> {
        // Mandou algo: a conversa volta ao fim, para a resposta aparecer.
        self.transcript.scroll_to_end();
        self.editor = new_editor();
        self.history.push(text);
        // Comando com argumento: `/model <id>` e `/effort <nível>`. O nome decide o comando; o resto é o argumento.
        let (head, arg) = text.split_once(char::is_whitespace).map_or((text, ""), |(h, a)| (h, a.trim()));
        let command = COMMANDS
            .iter()
            .find(|c| c.is(head))
            .filter(|c| arg.is_empty() || ARG_COMMANDS.contains(&c.name));
        match text {
            _ if command.is_some_and(|c| c.name == "/exit") => return Ok(true),
            _ if command.is_some_and(|c| c.name == "/restart-dev") => return self.restart_dev_command(),
            _ if command.is_some_and(|c| c.name == "/welcome-dev") => return self.leave_for(Next::Welcome),
            _ if command.is_some_and(|c| c.name == "/openrouter") => return self.leave_for(Next::OpenRouter),
            _ if command.is_some_and(|c| c.name == "/clear") => {
                self.send(Command::Clear);
                self.clear_screen()?;
            }
            _ if command.is_some_and(|c| c.name == "/undo") => {
                self.send(Command::Undo);
            }
            _ if command.is_some_and(|c| c.name == "/memory") => {
                self.send(Command::Memory);
            }
            _ if command.is_some_and(|c| c.name == "/think") => self.think_command()?,
            _ if command.is_some_and(|c| c.name == "/model") => self.model_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/context") => self.context_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/temp") => self.temperature_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/effort") => self.effort_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/init") => self.init_command()?,
            _ if command.is_some_and(|c| c.name == "/plan") => self.plan_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/notify") => self.notify_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/soul") => {
                let mut lines = match crate::app::soul::load(&self.settings.root) {
                    Some(text) => text.lines().map(note).collect(),
                    None => vec![note("sem SOUL.md. Rode `bitclaw soul` num terminal para responder às perguntas.")],
                };
                lines.push(note("mudanças no arquivo valem na próxima abertura do BitClaw."));
                lines.push(Line::default());
                self.print(lines)?;
            }
            _ if command.is_some_and(|c| c.name == "/skill") => self.skill_command(arg)?,
            _ if command.is_some_and(|c| c.name == "/skills") => {
                if self.settings.skills.is_empty() {
                    self.print(vec![note("nenhuma skill carregada."), Line::default()])?;
                } else {
                    self.picker = Some(Picker { query: String::new(), index: 0, by_name: false });
                }
            }
            _ if command.is_some_and(|c| c.name == "/status") => {
                self.status_panel = Some(StatusPanel::default());
            }
            _ if command.is_some_and(|c| c.name == "/help") => {
                let mut lines: Vec<Line<'static>> =
                    super::commands::visible().map(|c| note(&format!("{:<8} {}", c.name, c.desc))).collect();
                lines.push(note("enter envia · shift+enter ou ctrl+j nova linha · esc interrompe"));
                lines.push(note("roda do mouse, PageUp/PageDown ou shift+↑/↓ rolam a conversa · ctrl+end volta ao fim"));
                lines.push(note("clique num passo (▸) ou ctrl+o abre e fecha os comandos que o agente executou"));
                lines.push(note("ctrl+k abre a paleta: busca difusa entre comandos e ações, com o atalho de cada uma"));
                lines.push(note("ctrl+n e ctrl+p pulam entre as alterações das prévias, até com uma decisão pendente"));
                lines.push(note("arrastar seleciona e copia · ctrl+c com seleção copia de novo · --no-mouse devolve a seleção ao terminal"));
                lines.push(Line::default());
                self.print(lines)?;
            }
            command if command.starts_with('/') && !command.contains(char::is_whitespace) => {
                self.print(vec![
                    Line::from(Span::styled(format!("  comando desconhecido: {command}. Veja /help."), fg(YELLOW))),
                    Line::default(),
                ])?;
            }
            task => {
                let width = self.width()?;
                let mut lines = markdown::plain(task, width, Span::styled("❯ ", bold(YELLOW)), Style::default(), &palette());
                lines.push(Line::default());
                self.print(lines)?;
                self.set_cancel(false);
                self.stats.turns += 1;
                let text = super::mention::expand(&self.settings.root, task);
                self.send(Command::Submit(text));
                self.work =
                    Some(Work::new("pensando"));
            }
        }
        Ok(false)
    }

    // `/skill install <origem>` baixa e mostra a prévia; `/skill yes` instala; `/skill no` descarta.
    pub(super) fn skill_command(&mut self, arg: &str) -> io::Result<()> {
        let (sub, rest) = arg.split_once(char::is_whitespace).map_or((arg, ""), |(s, r)| (s, r.trim()));
        let lines = match sub {
            "install" | "instalar" => match skill_install::parse_args(rest) {
                _ if self.skill_job.is_some() => vec![note("já estou baixando uma skill; espere terminar.")],
                Err(e) => vec![Line::from(Span::styled(format!("  {e}"), fg(YELLOW)))],
                Ok(spec) => {
                    self.skill_pending = None;
                    let (tx, rx) = mpsc::channel();
                    let shown = spec.url.clone();
                    thread::spawn(move || {
                        let _ = tx.send(skill_install::stage(&spec));
                    });
                    self.skill_job = Some(rx);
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

    // Quando o download termina, mostra a prévia e guarda a skill até o usuário responder.
    pub(super) fn poll_skill_job(&mut self) -> io::Result<()> {
        let Some(rx) = &self.skill_job else { return Ok(()) };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err("o download terminou sem resposta".to_string()),
        };
        self.skill_job = None;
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

}
