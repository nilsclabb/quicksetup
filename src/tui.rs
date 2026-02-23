use crate::vault::{format_size, ImportResult, Vault, VaultItem};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{
        Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Wrap,
    },
    Frame,
};
use std::io;
use std::path::PathBuf;

/// Focus panel in the TUI
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Panel {
    Categories,
    Items,
    Search,
}

/// The main TUI application state
pub struct App {
    vault: Vault,
    items: Vec<VaultItem>,
    filtered_items: Vec<usize>, // indices into items
    categories: Vec<String>,
    selected_category: usize,
    item_list_state: ListState,
    category_list_state: ListState,
    selected_items: Vec<bool>,
    focus: Panel,
    search_query: String,
    searching: bool,
    show_preview: bool,
    preview_scroll: u16,
    status_message: Option<(String, StatusKind)>,
    should_quit: bool,
    show_help: bool,
    cwd: PathBuf,
}

#[derive(Clone)]
#[allow(dead_code)]
enum StatusKind {
    Success,
    Error,
    Info,
}

impl App {
    pub fn new() -> io::Result<Self> {
        let vault = Vault::open()?;
        let manifest = vault.load_manifest()?;
        let items = manifest.items;
        let categories = {
            let mut cats: Vec<String> = items.iter().map(|i| i.category.clone()).collect();
            cats.sort();
            cats.dedup();
            cats.insert(0, "All".to_string());
            cats
        };
        let item_count = items.len();
        let filtered: Vec<usize> = (0..item_count).collect();

        let mut category_list_state = ListState::default();
        category_list_state.select(Some(0));

        let mut item_list_state = ListState::default();
        if !filtered.is_empty() {
            item_list_state.select(Some(0));
        }

        let selected_items = vec![false; item_count];

        Ok(App {
            vault,
            items,
            filtered_items: filtered,
            categories,
            selected_category: 0,
            item_list_state,
            category_list_state,
            selected_items,
            focus: Panel::Items,
            search_query: String::new(),
            searching: false,
            show_preview: false,
            preview_scroll: 0,
            status_message: None,
            should_quit: false,
            show_help: false,
            cwd: std::env::current_dir().unwrap_or_default(),
        })
    }

    /// Reload items from the vault manifest
    fn reload(&mut self) -> io::Result<()> {
        let manifest = self.vault.load_manifest()?;
        self.items = manifest.items;
        self.categories = {
            let mut cats: Vec<String> = self.items.iter().map(|i| i.category.clone()).collect();
            cats.sort();
            cats.dedup();
            cats.insert(0, "All".to_string());
            cats
        };
        self.selected_items = vec![false; self.items.len()];
        self.apply_filter();
        Ok(())
    }

    /// Filter items based on selected category and search query
    fn apply_filter(&mut self) {
        let category = if self.selected_category == 0 {
            None
        } else {
            self.categories.get(self.selected_category).cloned()
        };

        let matcher = SkimMatcherV2::default();

        self.filtered_items = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                // Category filter
                if let Some(ref cat) = category {
                    if &item.category != cat {
                        return false;
                    }
                }
                // Search filter
                if !self.search_query.is_empty() {
                    let haystack = format!(
                        "{} {} {} {}",
                        item.name,
                        item.category,
                        item.tags.join(" "),
                        item.description
                    );
                    return matcher.fuzzy_match(&haystack, &self.search_query).is_some();
                }
                true
            })
            .map(|(i, _)| i)
            .collect();

        // Reset item selection
        if self.filtered_items.is_empty() {
            self.item_list_state.select(None);
        } else {
            self.item_list_state.select(Some(0));
        }
    }

    /// Get currently highlighted item
    fn current_item(&self) -> Option<&VaultItem> {
        self.item_list_state
            .selected()
            .and_then(|i| self.filtered_items.get(i))
            .and_then(|&idx| self.items.get(idx))
    }

    /// Handle keyboard events
    fn handle_event(&mut self, event: Event) -> io::Result<()> {
        if let Event::Key(key) = event {
            if key.kind != KeyEventKind::Press {
                return Ok(());
            }

            // Help overlay
            if self.show_help {
                self.show_help = false;
                return Ok(());
            }

            // Search mode
            if self.searching {
                match key.code {
                    KeyCode::Esc => {
                        self.searching = false;
                        self.focus = Panel::Items;
                    }
                    KeyCode::Enter => {
                        self.searching = false;
                        self.focus = Panel::Items;
                    }
                    KeyCode::Backspace => {
                        self.search_query.pop();
                        self.apply_filter();
                    }
                    KeyCode::Char(c) => {
                        self.search_query.push(c);
                        self.apply_filter();
                    }
                    _ => {}
                }
                return Ok(());
            }

            // Global keys
            match key.code {
                KeyCode::Char('q') => self.should_quit = true,
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.should_quit = true
                }
                KeyCode::Char('?') => self.show_help = true,
                KeyCode::Char('/') => {
                    self.searching = true;
                    self.focus = Panel::Search;
                }
                KeyCode::Tab => {
                    self.focus = match self.focus {
                        Panel::Categories => Panel::Items,
                        Panel::Items => Panel::Categories,
                        Panel::Search => Panel::Items,
                    };
                }
                KeyCode::Char('p') => {
                    self.show_preview = !self.show_preview;
                    self.preview_scroll = 0;
                }
                KeyCode::Char('x') => {
                    // Clear search
                    self.search_query.clear();
                    self.apply_filter();
                }
                _ => {}
            }

            // Panel-specific keys
            match self.focus {
                Panel::Categories => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        let i = self.selected_category;
                        self.selected_category = if i == 0 {
                            self.categories.len().saturating_sub(1)
                        } else {
                            i - 1
                        };
                        self.category_list_state
                            .select(Some(self.selected_category));
                        self.apply_filter();
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let i = self.selected_category;
                        self.selected_category = if i >= self.categories.len() - 1 {
                            0
                        } else {
                            i + 1
                        };
                        self.category_list_state
                            .select(Some(self.selected_category));
                        self.apply_filter();
                    }
                    KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                        self.focus = Panel::Items;
                    }
                    _ => {}
                },
                Panel::Items => match key.code {
                    KeyCode::Up | KeyCode::Char('k') => {
                        if let Some(selected) = self.item_list_state.selected() {
                            let count = self.filtered_items.len();
                            let new = if selected == 0 {
                                count.saturating_sub(1)
                            } else {
                                selected - 1
                            };
                            self.item_list_state.select(Some(new));
                            self.preview_scroll = 0;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if let Some(selected) = self.item_list_state.selected() {
                            let count = self.filtered_items.len();
                            let new = if selected >= count - 1 { 0 } else { selected + 1 };
                            self.item_list_state.select(Some(new));
                            self.preview_scroll = 0;
                        }
                    }
                    KeyCode::Left | KeyCode::Char('h') => {
                        self.focus = Panel::Categories;
                    }
                    KeyCode::Char(' ') => {
                        // Toggle selection
                        if let Some(selected) = self.item_list_state.selected() {
                            if let Some(&idx) = self.filtered_items.get(selected) {
                                self.selected_items[idx] = !self.selected_items[idx];
                            }
                        }
                    }
                    KeyCode::Enter => {
                        self.import_selected()?;
                    }
                    KeyCode::Char('d') => {
                        self.delete_current()?;
                    }
                    _ => {}
                },
                Panel::Search => {} // handled above
            }
        }

        Ok(())
    }

    /// Import selected items (or current item if none selected)
    fn import_selected(&mut self) -> io::Result<()> {
        let selected_indices: Vec<usize> = self
            .selected_items
            .iter()
            .enumerate()
            .filter(|&(_, &s)| s)
            .map(|(i, _)| i)
            .collect();

        let items_to_import: Vec<VaultItem> = if selected_indices.is_empty() {
            // Import just the current item
            match self.current_item() {
                Some(item) => vec![item.clone()],
                None => {
                    self.status_message =
                        Some(("No item selected".to_string(), StatusKind::Error));
                    return Ok(());
                }
            }
        } else {
            selected_indices
                .iter()
                .map(|&i| self.items[i].clone())
                .collect()
        };

        let mut successes = 0;
        let mut conflicts = 0;
        let mut errors = Vec::new();

        for item in &items_to_import {
            match self.vault.import(item, &self.cwd) {
                Ok(ImportResult::Success(_)) => successes += 1,
                Ok(ImportResult::Conflict(_path)) => {
                    // Try force import for conflicts
                    match self.vault.import_force(item, &self.cwd) {
                        Ok(_) => {
                            successes += 1;
                            conflicts += 1;
                        }
                        Err(e) => errors.push(format!("{}: {}", item.name, e)),
                    }
                }
                Err(e) => errors.push(format!("{}: {}", item.name, e)),
            }
        }

        // Clear selections
        self.selected_items = vec![false; self.items.len()];

        let msg = if errors.is_empty() {
            if conflicts > 0 {
                format!(
                    "✓ Imported {} items ({} overwritten)",
                    successes, conflicts
                )
            } else {
                format!("✓ Imported {} items", successes)
            }
        } else {
            format!(
                "Imported {} items, {} errors: {}",
                successes,
                errors.len(),
                errors.join(", ")
            )
        };

        let kind = if errors.is_empty() {
            StatusKind::Success
        } else {
            StatusKind::Error
        };

        self.status_message = Some((msg, kind));
        Ok(())
    }

    /// Delete the currently highlighted item
    fn delete_current(&mut self) -> io::Result<()> {
        if let Some(item) = self.current_item().cloned() {
            self.vault.remove(&item.id)?;
            self.reload()?;
            self.status_message = Some((
                format!("✓ Removed '{}' from vault", item.name),
                StatusKind::Success,
            ));
        }
        Ok(())
    }

    /// Render the TUI
    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();

        // Main layout: header, body, footer
        let main_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Min(5),   // Body
                Constraint::Length(2), // Footer / status
            ])
            .split(area);

        self.draw_header(frame, main_chunks[0]);
        self.draw_body(frame, main_chunks[1]);
        self.draw_footer(frame, main_chunks[2]);

        // Help overlay
        if self.show_help {
            self.draw_help_overlay(frame, area);
        }
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let header_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(20), Constraint::Length(12)])
            .split(area);

        // Title + search
        let search_display = if self.searching {
            format!("🔍 Search: {}▏", self.search_query)
        } else if !self.search_query.is_empty() {
            format!("🔍 \"{}\" (x to clear)", self.search_query)
        } else {
            "⚡ QuickSetup Vault".to_string()
        };

        let title_style = if self.searching {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::Cyan).bold()
        };

        let header = Paragraph::new(search_display)
            .style(title_style)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray)),
            );
        frame.render_widget(header, header_chunks[0]);

        // Help hint
        let help = Paragraph::new(" [?] Help")
            .style(Style::default().fg(Color::DarkGray))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray)),
            );
        frame.render_widget(help, header_chunks[1]);
    }

    fn draw_body(&mut self, frame: &mut Frame, area: Rect) {
        // Body: sidebar | items | optional preview
        let constraints = if self.show_preview {
            vec![
                Constraint::Length(18),
                Constraint::Percentage(40),
                Constraint::Percentage(40),
            ]
        } else {
            vec![Constraint::Length(18), Constraint::Min(30)]
        };

        let body_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(constraints)
            .split(area);

        self.draw_categories(frame, body_chunks[0]);
        self.draw_items(frame, body_chunks[1]);

        if self.show_preview && body_chunks.len() > 2 {
            self.draw_preview(frame, body_chunks[2]);
        }
    }

    fn draw_categories(&mut self, frame: &mut Frame, area: Rect) {
        let items_per_cat = self.category_counts();

        let items: Vec<ListItem> = self
            .categories
            .iter()
            .enumerate()
            .map(|(i, cat)| {
                let count = items_per_cat.get(i).unwrap_or(&0);
                let indicator = if i == self.selected_category {
                    "▸"
                } else {
                    " "
                };
                let style = if self.focus == Panel::Categories && i == self.selected_category {
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else if i == self.selected_category {
                    Style::default().fg(Color::White)
                } else {
                    Style::default().fg(Color::Gray)
                };
                ListItem::new(format!("{} {} ({})", indicator, cat, count)).style(style)
            })
            .collect();

        let border_color = if self.focus == Panel::Categories {
            Color::Cyan
        } else {
            Color::DarkGray
        };

        let list = List::new(items).block(
            Block::default()
                .title(" Categories ")
                .title_style(Style::default().fg(Color::White).bold())
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border_color)),
        );

        frame.render_stateful_widget(list, area, &mut self.category_list_state);
    }

    fn draw_items(&mut self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .filtered_items
            .iter()
            .map(|&idx| {
                let item = &self.items[idx];
                let selected = self.selected_items[idx];
                let check = if selected { "◉" } else { "○" };
                let icon = if item.sensitive {
                    "🔒"
                } else if item.is_directory {
                    "📁"
                } else {
                    "📄"
                };
                let size = format_size(self.vault.item_size(item));
                let tags = if item.tags.is_empty() || (item.tags.len() == 1 && item.tags[0].is_empty()) {
                    String::new()
                } else {
                    item.tags.join(",")
                };

                let line = Line::from(vec![
                    Span::styled(
                        format!(" {} {} ", check, icon),
                        if selected {
                            Style::default().fg(Color::Green)
                        } else {
                            Style::default()
                        },
                    ),
                    Span::styled(
                        format!("{:<24}", truncate_str(&item.name, 24)),
                        Style::default().fg(Color::White),
                    ),
                    Span::styled(
                        format!("{:<16}", truncate_str(&tags, 16)),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        format!("{:>6}", size),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]);

                ListItem::new(line)
            })
            .collect();

        let border_color = if self.focus == Panel::Items {
            Color::Cyan
        } else {
            Color::DarkGray
        };

        let count = self.filtered_items.len();
        let total = self.items.len();
        let title = if count < total {
            format!(" Items ({}/{}) ", count, total)
        } else {
            format!(" Items ({}) ", total)
        };

        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(30, 40, 60))
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )
            .block(
                Block::default()
                    .title(title)
                    .title_style(Style::default().fg(Color::White).bold())
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(border_color)),
            );

        frame.render_stateful_widget(list, area, &mut self.item_list_state);

        // Scrollbar
        if !self.filtered_items.is_empty() {
            let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓"));
            let mut scrollbar_state = ScrollbarState::new(self.filtered_items.len())
                .position(self.item_list_state.selected().unwrap_or(0));
            frame.render_stateful_widget(
                scrollbar,
                area.inner(ratatui::layout::Margin {
                    vertical: 1,
                    horizontal: 0,
                }),
                &mut scrollbar_state,
            );
        }
    }

    fn draw_preview(&self, frame: &mut Frame, area: Rect) {
        let content = match self.current_item() {
            Some(item) => {
                let mut lines = vec![
                    Line::from(vec![
                        Span::styled("Name: ", Style::default().fg(Color::DarkGray)),
                        Span::styled(&item.name, Style::default().fg(Color::White).bold()),
                    ]),
                    Line::from(vec![
                        Span::styled("Category: ", Style::default().fg(Color::DarkGray)),
                        Span::styled(&item.category, Style::default().fg(Color::Yellow)),
                    ]),
                    Line::from(vec![
                        Span::styled("Target: ", Style::default().fg(Color::DarkGray)),
                        Span::styled(&item.target_path, Style::default().fg(Color::Green)),
                    ]),
                ];

                if !item.description.is_empty() {
                    lines.push(Line::from(vec![
                        Span::styled("Desc: ", Style::default().fg(Color::DarkGray)),
                        Span::styled(&item.description, Style::default().fg(Color::White)),
                    ]));
                }

                lines.push(Line::from("─".repeat(area.width as usize - 4)));

                // File content preview
                match self.vault.preview(item) {
                    Ok(Some(content)) => {
                        for line in content.lines() {
                            lines.push(Line::from(
                                Span::styled(line.to_string(), Style::default().fg(Color::Gray)),
                            ));
                        }
                    }
                    Ok(None) => {
                        lines.push(Line::from(Span::styled(
                            "[Sensitive — content hidden]",
                            Style::default().fg(Color::Red),
                        )));
                    }
                    Err(_) => {
                        lines.push(Line::from(Span::styled(
                            "[Could not read file]",
                            Style::default().fg(Color::Red),
                        )));
                    }
                }

                Text::from(lines)
            }
            None => Text::from(Span::styled(
                "No item selected",
                Style::default().fg(Color::DarkGray),
            )),
        };

        let preview = Paragraph::new(content)
            .scroll((self.preview_scroll, 0))
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .title(" Preview ")
                    .title_style(Style::default().fg(Color::White).bold())
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray)),
            );
        frame.render_widget(preview, area);
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let selected_count = self.selected_items.iter().filter(|&&s| s).count();

        let footer_text = if let Some((ref msg, ref kind)) = self.status_message {
            let color = match kind {
                StatusKind::Success => Color::Green,
                StatusKind::Error => Color::Red,
                StatusKind::Info => Color::Yellow,
            };
            Line::from(Span::styled(msg.clone(), Style::default().fg(color)))
        } else if selected_count > 0 {
            Line::from(vec![
                Span::styled(
                    format!(" {} selected ", selected_count),
                    Style::default().fg(Color::Green).bold(),
                ),
                Span::styled(
                    "│ [Enter] Import  [Space] Toggle  [/] Search  [p] Preview  [d] Delete  [q] Quit",
                    Style::default().fg(Color::DarkGray),
                ),
            ])
        } else {
            Line::from(Span::styled(
                " [Space] Select  [Enter] Import  [/] Search  [p] Preview  [d] Delete  [Tab] Switch  [q] Quit",
                Style::default().fg(Color::DarkGray),
            ))
        };

        let footer = Paragraph::new(footer_text);
        frame.render_widget(footer, area);
    }

    fn draw_help_overlay(&self, frame: &mut Frame, area: Rect) {
        let help_area = centered_rect(60, 70, area);
        frame.render_widget(Clear, help_area);

        let help_text = vec![
            Line::from(Span::styled(
                "⚡ QuickSetup Help",
                Style::default().fg(Color::Cyan).bold(),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("Navigation", Style::default().fg(Color::Yellow).bold()),
            ]),
            Line::from("  ↑/k, ↓/j    Move up/down"),
            Line::from("  ←/h, →/l    Move left/right"),
            Line::from("  Tab          Switch panel"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Actions", Style::default().fg(Color::Yellow).bold()),
            ]),
            Line::from("  Space        Toggle selection"),
            Line::from("  Enter        Import selected items"),
            Line::from("  d            Delete current item"),
            Line::from("  p            Toggle preview panel"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Search", Style::default().fg(Color::Yellow).bold()),
            ]),
            Line::from("  /            Start search"),
            Line::from("  Esc          Cancel search"),
            Line::from("  x            Clear search"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Other", Style::default().fg(Color::Yellow).bold()),
            ]),
            Line::from("  ?            Toggle help"),
            Line::from("  q / Ctrl-C   Quit"),
            Line::from(""),
            Line::from(Span::styled(
                "Press any key to close",
                Style::default().fg(Color::DarkGray),
            )),
        ];

        let help = Paragraph::new(help_text).block(
            Block::default()
                .title(" Help ")
                .title_style(Style::default().fg(Color::Cyan).bold())
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Cyan)),
        );

        frame.render_widget(help, help_area);
    }

    fn category_counts(&self) -> Vec<usize> {
        self.categories
            .iter()
            .map(|cat| {
                if cat == "All" {
                    self.items.len()
                } else {
                    self.items.iter().filter(|i| &i.category == cat).count()
                }
            })
            .collect()
    }
}

/// Run the TUI application
pub fn run_tui() -> io::Result<()> {
    let mut app = App::new()?;

    if app.items.is_empty() {
        println!("Your vault is empty! Add files with: qs add <path>");
        println!("Example: qs add .editorconfig --name \"EditorConfig\" --category configs");
        return Ok(());
    }

    // Install panic hook to restore terminal on crash
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        ratatui::restore();
        original_hook(panic_info);
    }));

    let mut terminal = ratatui::init();
    terminal.clear()?;

    let result = (|| -> io::Result<()> {
        loop {
            terminal.draw(|frame| app.draw(frame))?;

            if let Ok(event) = event::read() {
                app.handle_event(event)?;
            }

            if app.should_quit {
                break;
            }
        }
        Ok(())
    })();

    ratatui::restore();
    result
}

/// Create a centered rect
fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

/// Truncate a string with ellipsis (Unicode-safe)
fn truncate_str(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len.saturating_sub(1)).collect();
        format!("{}…", truncated)
    }
}
