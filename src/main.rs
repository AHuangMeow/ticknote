use std::io::{Error, Result, Stdout, Write, stdout};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent},
    execute, queue, style,
    terminal::{self, ClearType},
};

struct RawMode;

impl RawMode {
    fn new() -> Result<RawMode> {
        terminal::enable_raw_mode()?;
        Ok(RawMode)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

struct RawModeGuard {
    stdout: Stdout,
    _raw: RawMode,
}

impl RawModeGuard {
    fn new(mut stdout: Stdout) -> Result<RawModeGuard> {
        let raw = RawMode::new()?;

        if let Err(e) = execute!(stdout, terminal::EnterAlternateScreen, cursor::Hide) {
            let _ = execute!(stdout, terminal::LeaveAlternateScreen, cursor::Show);
            let _ = stdout.flush();
            return Err(e);
        }

        stdout.flush()?;

        Ok(RawModeGuard { stdout, _raw: raw })
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = execute!(self.stdout, terminal::LeaveAlternateScreen, cursor::Show);
        let _ = self.stdout.flush();
    }
}

struct Brush<'a> {
    stdout: &'a mut Stdout,
}

impl<'a> Brush<'a> {
    fn new(stdout: &mut Stdout) -> Brush<'_> {
        Brush { stdout }
    }

    fn clear_screen(&mut self) -> Result<()> {
        queue!(self.stdout, terminal::Clear(ClearType::All),)
    }

    fn flush(&mut self) -> Result<()> {
        self.stdout.flush()
    }

    fn text(&mut self, x: u16, y: u16, msg: &str) -> Result<()> {
        queue!(self.stdout, cursor::MoveTo(x, y), style::Print(msg),)
    }

    fn border(&mut self, from: (u16, u16), to: (u16, u16)) -> Result<()> {
        if to.0 < from.0 + 2 || to.1 < from.1 + 2 {
            return Err(Error::other(format!(
                "invalid border range: from {:?} to {:?}",
                from, to
            )));
        }

        let to = (to.0 - 1, to.1 - 1);

        self.text(from.0, from.1, "┏")?;
        self.text(to.0, from.1, "┓")?;
        self.text(from.0, to.1, "┗")?;
        self.text(to.0, to.1, "┛")?;

        for x in (from.0 + 1)..to.0 {
            self.text(x, from.1, "━")?;
            self.text(x, to.1, "━")?;
        }

        for y in (from.1 + 1)..to.1 {
            self.text(from.0, y, "┃")?;
            self.text(to.0, y, "┃")?;
        }

        Ok(())
    }
}

struct App<'a> {
    stdout: &'a mut Stdout,
    terminal_size: (u16, u16),
    should_exit: Arc<AtomicBool>,
}

impl<'a> App<'a> {
    fn new(stdout: &mut Stdout, should_exit: Arc<AtomicBool>) -> Result<App<'_>> {
        let terminal_size = terminal::size()?;
        Ok(App {
            stdout,
            terminal_size,
            should_exit,
        })
    }

    fn run(mut self) -> Result<()> {
        self.redraw()?;
        loop {
            if self.should_exit.load(Ordering::Relaxed) {
                break Ok(());
            }

            if event::poll(std::time::Duration::from_millis(100))? {
                match event::read()? {
                    Event::Key(KeyEvent {
                        code: KeyCode::Esc, ..
                    }) => break Ok(()),

                    Event::Key(KeyEvent {
                        code: KeyCode::Char('c'),
                        modifiers,
                        ..
                    }) if modifiers.contains(event::KeyModifiers::CONTROL) => break Ok(()),

                    Event::Resize(x, y) => {
                        self.terminal_size = (x, y);
                        self.redraw()?;
                    }

                    _ => continue,
                }
            }
        }
    }

    fn redraw(&mut self) -> Result<()> {
        let mut brush = Brush::new(self.stdout);
        brush.clear_screen()?;

        match self.terminal_size {
            (x, y) if x < 25 || y < 3 => brush.text(0, y / 2, "Terminal size too small")?,
            (x, y) if x < 80 || y < 24 => {
                brush.border((0, 0), self.terminal_size)?;
                let x = self.terminal_size.0 / 2 - 11;
                let y = self.terminal_size.1 / 2;
                brush.text(x, y, "Terminal size too small")?;
            }
            _ => brush.border((0, 0), self.terminal_size)?,
        }
        brush.flush()?;

        Ok(())
    }
}

fn main() -> Result<()> {
    let stdout = stdout();
    let mut raw_mode_guard = RawModeGuard::new(stdout)?;

    let should_exit = Arc::new(AtomicBool::new(false));
    {
        let should_exit = Arc::clone(&should_exit);
        ctrlc::set_handler(move || {
            should_exit.store(true, Ordering::Relaxed);
        })
        .map_err(|e| Error::other(e.to_string()))?;
    }

    App::new(&mut raw_mode_guard.stdout, should_exit)?.run()?;
    Ok(())
}
