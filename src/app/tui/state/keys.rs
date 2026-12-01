//! Métodos de estado de um grupo: ver `state/mod.rs` para o tipo e a fila.

use super::*;

impl AppState {
    // Troca a menção pela sugestão escolhida e deixa o cursor depois dela.
    pub(in crate::app::tui) fn accept_mention(&mut self, m: &Mention, chosen: usize) {
        let ratatui_textarea::DataCursor(row, col) = self.editor.cursor();
        let mut lines: Vec<String> = self.editor.lines().to_vec();
        let (line, new_col) = mention::apply(&lines[row], m.start, col, &m.entries[chosen]);
        lines[row] = line;
        self.editor = new_editor();
        self.editor.insert_str(lines.join("\n"));
        self.editor.move_cursor(CursorMove::Jump(row as u16, new_col as u16));
        self.menu_index = 0;
    }

    // Copia o que está selecionado e avisa no rodapé. Um clique sem arrastar só limpa a seleção.
    pub(in crate::app::tui) fn copy_selection(&mut self) {
        match self.transcript.selected_text() {
            Some(text) => {
                let how = clipboard::copy(&text);
                self.flash = Some((Instant::now(), format!("{how} · {} caracteres", text.chars().count())));
            }
            None => self.transcript.selection = None,
        }
    }

    // Teclas do painel de esforço. ←/→ mudam o nível, Enter aplica (pelo mesmo caminho do `/effort <nível>`) e Esc fecha.
    pub(in crate::app::tui) fn effort_panel_key(&mut self, key: KeyEvent) -> io::Result<bool> {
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
    pub(in crate::app::tui) fn jump_to_change(&mut self, forward: bool) {
        let height = usize::from(self.chat_area.height);
        let text = match self.transcript.jump(forward, height) {
            Some((at, total)) => format!("alteração {at} de {total}"),
            None if !self.transcript.has_changes() => "nenhuma alteração na conversa".to_string(),
            None if forward => "nenhuma alteração adiante".to_string(),
            None => "nenhuma alteração antes desta".to_string(),
        };
        self.flash = Some((Instant::now(), text));
    }

    // A menção `@` sob o cursor e as sugestões para ela. `None` se não há menção, se `Esc` a fechou
    // ou se o agente está trabalhando.
    pub(in crate::app::tui) fn mention_matches(&self) -> Option<Mention> {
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
    pub(in crate::app::tui) fn menu_matches(&self) -> Vec<&'static Cmd> {
        let lines = self.editor.lines();
        match lines {
            // Comando recuperado do histórico: sem menu, para ↑ e ↓ seguirem no histórico.
            [line] if self.work.is_none() && !self.history.browsing() && line.starts_with('/') && !line.contains(char::is_whitespace) => {
                commands::visible().filter(|c| c.starts_with(line)).collect()
            }
            _ => Vec::new(),
        }
    }

    // Roda da mouse rola a conversa; arrastar nela seleciona e, ao soltar, copia.
    pub(in crate::app::tui) fn on_mouse(&mut self, ev: MouseEvent) {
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
    pub(in crate::app::tui) fn palette_input(&mut self, key: KeyEvent) -> PaletteEffect {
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
    pub(in crate::app::tui) fn approval_key(&mut self, key: KeyEvent) -> Decision {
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

    pub(in crate::app::tui) fn picker_key(&mut self, key: KeyEvent) -> io::Result<bool> {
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
    pub(in crate::app::tui) fn point_at(&self, col: u16, row: u16) -> Point {
        let first = self.transcript.first_visible(usize::from(self.chat_area.height));
        Point { row: first + usize::from(row.saturating_sub(self.chat_area.y)), col: usize::from(col.saturating_sub(self.chat_area.x)) }
    }

    // PageUp/PageDown rolam meia tela; Shift+↑/↓, uma linha; Ctrl+Home e Ctrl+End vão ao começo e ao fim;
    // Ctrl+N e Ctrl+P pulam entre as alterações.
    // Devolve `true` se a tecla era de rolagem.
    pub(in crate::app::tui) fn scroll_key(&mut self, key: KeyEvent) -> bool {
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
    pub(in crate::app::tui) fn status_panel_key(&mut self, key: KeyEvent) -> io::Result<bool> {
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

    // Teclas do painel de modelos. Enter escolhe e fecha; Esc fecha sem trocar. Devolve `true` para sair (nunca sai).
    pub(in crate::app::tui) fn model_picker_key(&mut self, key: KeyEvent) -> io::Result<bool> {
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

    // Trata uma tecla. Devolve `true` para sair.
    pub(in crate::app::tui) fn on_key(&mut self, key: KeyEvent) -> io::Result<bool> {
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

    // Teclas da paleta (`ctrl+k`). Enter faz a ação escolhida; Tab põe o comando no editor, para
    // completar o argumento; Esc fecha. Devolve `true` para sair (só se a ação for `/exit`).
    pub(in crate::app::tui) fn palette_key(&mut self, key: KeyEvent) -> io::Result<bool> {
        match self.palette_input(key) {
            PaletteEffect::None => Ok(false),
            PaletteEffect::Submit(name) => self.submit(name),
        }
    }
}
