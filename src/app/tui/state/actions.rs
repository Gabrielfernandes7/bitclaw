//! Métodos de estado de um grupo: ver `state/mod.rs` para o tipo e a fila.

use super::*;

impl AppState {
    // `/clear`: apaga a tela e o scrollback e recomeça com o cabeçalho, como no Claude Code.
    pub(in crate::app::tui) fn active_model(&self) -> ModelInfo {
        locked(&self.settings.model).clone()
    }

    // `/effort`: sem argumento abre o painel deslizante com os níveis deste modelo; com um, valida e aplica.
    pub(in crate::app::tui) fn effort_command(&mut self, arg: &str) -> io::Result<()> {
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

    // Sai da interface para `next`; o `run` faz a ação depois. Não sai com uma tarefa em andamento.
    pub(in crate::app::tui) fn leave_for(&mut self, next: Next) -> io::Result<bool> {
        if self.work.is_some() {
            self.print(vec![note("espere a tarefa terminar para sair."), Line::default()])?;
            return Ok(false);
        }
        self.next = next;
        Ok(true)
    }

    // `/model show [nome]`: ficha do modelo pedido, ou do ativo se não vier nome.
    pub(in crate::app::tui) fn model_show(&mut self, name: Option<&str>) -> io::Result<()> {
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
    // `BRICKBOT_NOTIFY=1` os deixa ligados desde a abertura.
    pub(in crate::app::tui) fn notify_command(&mut self, arg: &str) -> io::Result<()> {
        self.notify = match arg {
            "" => !self.notify,
            "on" | "ligar" | "sim" => true,
            "off" | "desligar" | "não" | "nao" => false,
            _ => return self.print(vec![note("uso: /notify [on|off]"), Line::default()]),
        };
        let text = if self.notify {
            "avisos ligados: com a janela fora de foco, aprovação pendente e fim de tarefa avisam pelo terminal \
             (notificação no iTerm2, WezTerm, Ghostty e kitty; sino no Terminal.app). BRICKBOT_NOTIFY=1 liga desde a abertura."
        } else {
            "avisos desligados."
        };
        self.print(vec![note(text), Line::default()])
    }

    // `/restart-dev`: recompila e, se deu certo, sai para o `run` reabrir o binário novo. Se a compilação
    // falhar, mostra o fim da saída do compilador e continua na sessão atual. Devolve `true` para sair.
    pub(in crate::app::tui) fn restart_dev_command(&mut self) -> io::Result<bool> {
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

    // `/temp`: sem argumento mostra a temperatura e o que ela muda; com um valor (ou `reset`), troca.
    pub(in crate::app::tui) fn temperature_command(&mut self, arg: &str) -> io::Result<()> {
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

    // `/context`: sem argumento mostra a janela e o que muda ao mexer nela; com um valor (ou `reset`), troca.
    pub(in crate::app::tui) fn context_command(&mut self, arg: &str) -> io::Result<()> {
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

    // `/init`: o agente monta o rascunho e pede aprovação; a prévia aparece como as outras edições.
    pub(in crate::app::tui) fn init_command(&mut self) -> io::Result<()> {
        if self.work.is_some() {
            return self.print(vec![note("espere a tarefa terminar para criar o AGENTS.md."), Line::default()]);
        }
        self.set_cancel(false);
        self.send(Command::Init);
        self.work = Some(Work::new("montando AGENTS.md"));
        Ok(())
    }

    pub(in crate::app::tui) fn interrupt(&mut self) {
        if let Some(work) = &mut self.work {
            work.cancelling = true;
            self.set_cancel(true);
        }
    }

    // `/model`: sem argumento abre o painel; com um id, troca direto. A troca espera a tarefa atual.
    pub(in crate::app::tui) fn model_command(&mut self, arg: &str) -> io::Result<()> {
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

    // `/plan [on|off]`: liga, desliga ou alterna o modo Plan. Vale já no próximo passo do agente.
    pub(in crate::app::tui) fn plan_command(&mut self, arg: &str) -> io::Result<()> {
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

    pub(in crate::app::tui) fn switch_model(&mut self, model: ModelInfo) {
        self.send(Command::SwitchModel(model));
    }

    // `/think`: liga no padrão do modelo ou desliga. É um atalho de `/effort`.
    pub(in crate::app::tui) fn think_command(&mut self) -> io::Result<()> {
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

    // Aplica os eventos que o agente mandou.
    // Devolve se algum evento foi aplicado (a tela precisa ser redesenhada).
    pub(in crate::app::tui) fn drain_events(&mut self) -> Result<bool, String> {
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
                    let batchable = !runs && preview.kind == brickbot::tools::PreviewKind::Change;
                    match &mut self.work {
                        // `a` já foi dito neste turno: a edição passa, e a prévia acima mostra o que foi aplicado.
                        Some(w) if w.approve_all && batchable => {
                            let _ = reply.send(true);
                        }
                        Some(w) => {
                            w.approval = Some(reply);
                            w.approval_runs = runs;
                            w.approval_batchable = batchable;
                            self.alert(if runs { "BrickBot: um script espera aprovação" } else { "BrickBot: uma alteração espera aprovação" });
                        }
                        None => {
                            let _ = reply.send(false);
                        }
                    }
                }
                UiEvent::Done { result, usage } => {
                    self.usage = Some(usage);
                    self.work = None;
                    self.alert(if result.is_ok() { "BrickBot: tarefa concluída" } else { "BrickBot: a tarefa parou com erro" });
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
    pub(in crate::app::tui) fn poll_skill_job(&mut self) -> io::Result<()> {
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
    pub(in crate::app::tui) fn skill_command(&mut self, arg: &str) -> io::Result<()> {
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
                        note("ela aparece em /skills quando o BrickBot for aberto de novo."),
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

    // Envia o texto do editor: comando `/` ou tarefa para o agente. Devolve `true` para sair.
    pub(in crate::app::tui) fn submit(&mut self, text: &str) -> io::Result<bool> {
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
                    None => vec![note("sem SOUL.md. Rode `brickbot soul` num terminal para responder às perguntas.")],
                };
                lines.push(note("mudanças no arquivo valem na próxima abertura do BrickBot."));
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
            _ if command.is_some_and(|c| c.name == "/fetch") => {
                if arg.is_empty() {
                    self.print(vec![note("uso: /fetch <url>  (a busca pede a sua confirmação)"), Line::default()])?;
                } else {
                    // O pedido vai ao modelo como uma tarefa; a conversa mostra o que a pessoa digitou.
                    let ask = format!("Use a ferramenta fetch na URL {arg} e responda com um resumo do que a página diz.");
                    self.start_task(text, &ask)?;
                }
            }
            task => self.start_task(task, task)?,
        }
        Ok(false)
    }

    // Começa um turno: `shown` é o que aparece na conversa, `sent` é o que o modelo recebe.
    fn start_task(&mut self, shown: &str, sent: &str) -> io::Result<()> {
        let width = self.width()?;
        let mut lines = markdown::plain(shown, width, Span::styled("❯ ", bold(YELLOW)), Style::default(), &palette());
        lines.push(Line::default());
        self.print(lines)?;
        self.set_cancel(false);
        self.stats.turns += 1;
        let text = super::mention::expand(&self.settings.root, sent);
        self.send(Command::Submit(text));
        self.work = Some(Work::new("pensando"));
        Ok(())
    }
}
