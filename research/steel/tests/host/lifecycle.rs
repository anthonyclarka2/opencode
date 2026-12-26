use super::{ENTRY, MANIFEST, MODULE, digest};
use std::sync::{Arc, Mutex};
use steel::steel_vm::{engine::Engine, register_fn::RegisterFn};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Personal,
    Installed,
}

enum Event {
    Theme(String),
    Compact,
    Route(String),
}

struct Generation {
    vm: Engine,
    pending: Arc<Mutex<Vec<Event>>>,
}

struct Window {
    source: Source,
    approval: Option<(Source, [u8; 32], bool)>,
    live: Option<Generation>,
    preference: Arc<Mutex<String>>,
    enabled: bool,
    writes: usize,
    routes: Vec<String>,
}

impl Window {
    fn new(source: Source) -> Self {
        Self {
            source,
            approval: None,
            live: None,
            preference: Arc::new(Mutex::new("system".into())),
            enabled: true,
            writes: 0,
            routes: vec![],
        }
    }

    fn revoke(&mut self) {
        self.approval = None;
        self.live = None;
    }

    fn approve(&mut self, entry: &str, module: &str, write: bool) {
        self.approval = Some((self.source, digest(MANIFEST, entry, module), write));
    }

    fn reload(&mut self, entry: &str, module: &str) -> Result<(), String> {
        let (source, hash, write) = self.approval.ok_or("no approval")?;
        if source != self.source
            || (source == Source::Installed && hash != digest(MANIFEST, entry, module))
        {
            return Err("approval required".into());
        }
        let mut vm = Engine::new_sandboxed();
        let pending = Arc::new(Mutex::new(Vec::new()));
        let queue = Arc::clone(&pending);
        let pref = Arc::clone(&self.preference);
        let reads = Arc::clone(&pending);
        vm.register_fn("read-theme", move || {
            reads
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find_map(|event| match event {
                    Event::Theme(name) => Some(name.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| pref.lock().unwrap().clone())
        });
        vm.register_fn("set-theme", move |name: String| {
            if matches!(name.as_str(), "system" | "light" | "dark") {
                queue.lock().unwrap().push(Event::Theme(name));
            }
        });
        let queue = Arc::clone(&pending);
        vm.register_fn("dispatch", move |id: String| {
            if id != "session.compact" || !write {
                return "denied".to_string();
            }
            queue.lock().unwrap().push(Event::Compact);
            "queued".to_string()
        });
        let queue = Arc::clone(&pending);
        vm.register_fn("route", move |kind: String| {
            queue.lock().unwrap().push(Event::Route(kind))
        });
        vm.register_steel_module("theme.scm".into(), module.into());
        vm.run(
            "(define (theme-scheme) (string->symbol (read-theme)))
            (define (set-theme-scheme! s) (set-theme (symbol->string s)))
            (define (run-command! id) (string->symbol (dispatch id)))
            (define (log! kind) (route (symbol->string kind)))",
        )
        .map_err(|e| e.to_string())?;
        vm.run(entry.to_owned()).map_err(|e| e.to_string())?;
        if !pending.lock().unwrap().is_empty() {
            return Err("setup effects".into());
        }
        self.live = Some(Generation { vm, pending });
        Ok(())
    }

    fn eval(&mut self, expression: &'static str) -> String {
        self.live
            .as_mut()
            .unwrap()
            .vm
            .run(expression)
            .unwrap()
            .last()
            .unwrap()
            .to_string()
    }

    fn theme(&self) -> String {
        self.preference.lock().unwrap().clone()
    }

    fn flush(&mut self) {
        let Some(live) = &self.live else { return };
        for event in std::mem::take(&mut *live.pending.lock().unwrap()) {
            match event {
                Event::Theme(name) => *self.preference.lock().unwrap() = name,
                Event::Compact if self.enabled => self.writes += 1,
                Event::Compact => (),
                Event::Route(kind) => self.routes.push(kind),
            }
        }
    }
}

#[test]
fn both_sources_require_separate_approval_and_grants() {
    for source in [Source::Personal, Source::Installed] {
        let mut window = Window::new(source);
        assert!(window.reload(ENTRY, MODULE).is_err());
        window.approve(ENTRY, MODULE, false);
        window.reload(ENTRY, MODULE).unwrap();
        assert_eq!(window.eval("(compact)"), "denied");
        let changed = MODULE.replace("'light", "'dark");
        let result = window.reload(ENTRY, &changed);
        assert_eq!(result.is_ok(), source == Source::Personal);
        window.eval("(cycle-theme)");
        window.flush();
        assert_eq!(
            window.theme(),
            if source == Source::Personal {
                "dark"
            } else {
                "light"
            }
        );
        window.approve(ENTRY, &changed, true);
        window.reload(ENTRY, &changed).unwrap();
        assert_eq!(window.eval("(compact)"), "queued");
        window.flush();
        assert_eq!(window.writes, 1);
        window.revoke();
        assert!(window.reload(ENTRY, &changed).is_err());
    }
}

#[test]
fn dispatch_counts_and_reload() {
    for source in [Source::Personal, Source::Installed] {
        let mut w = Window::new(source);
        w.approve(ENTRY, MODULE, true);
        w.reload(ENTRY, MODULE).unwrap();
        assert_eq!(w.eval(r#"(run-command! "unknown")"#), "denied");
        w.enabled = false;
        assert_eq!(w.eval("(compact)"), "queued");
        w.flush();
        assert_eq!(w.writes, 0);
        w.enabled = true;
        for _ in 0..10 {
            let previous = Arc::downgrade(&w.live.as_ref().unwrap().pending);
            w.eval("(begin (compact) (route-changed 'old) (cycle-theme))");
            w.reload(ENTRY, MODULE).unwrap();
            assert!(previous.upgrade().is_none());
        }
        let setup = format!("{ENTRY}\n(compact)");
        w.approve(&setup, MODULE, true);
        assert_eq!(w.reload(&setup, MODULE).unwrap_err(), "setup effects");
        w.approve("(", MODULE, true);
        assert!(w.reload("(", MODULE).is_err());
        w.eval("(begin (compact) (route-changed 'session))");
        w.flush();
        assert_eq!(w.writes, 1);
        assert_eq!(w.routes, ["session"]);
        assert_eq!(w.theme(), "system");
        for _ in 0..3 {
            w.eval("(cycle-theme)");
        }
        w.flush();
        assert_eq!(w.theme(), "system");
        for _ in 0..3 {
            w.eval("(cycle-theme)");
            w.flush();
        }
        w.eval("(set-theme-scheme! 'invalid)");
        w.flush();
        assert_eq!(w.theme(), "system");
        w.eval("(compact)");
        w.live = None;
        w.flush();
        assert_eq!(w.writes, 1);
    }
}

#[test]
fn identical_ids_in_two_windows_keep_independent_permissions() {
    let mut personal = Window::new(Source::Personal);
    let mut installed = Window::new(Source::Installed);
    personal.approve(ENTRY, MODULE, true);
    installed.approval = personal.approval;
    assert!(installed.reload(ENTRY, MODULE).is_err());
    installed.approve(ENTRY, MODULE, false);
    personal.reload(ENTRY, MODULE).unwrap();
    installed.reload(ENTRY, MODULE).unwrap();
    assert_eq!(personal.eval("(compact)"), "queued");
    personal.revoke();
    personal.flush();
    assert_eq!(personal.writes, 0);
    assert_eq!(installed.eval("(compact)"), "denied");
    installed.eval("(route-changed 'home)");
    installed.flush();
    assert_eq!(installed.routes, ["home"]);
}
