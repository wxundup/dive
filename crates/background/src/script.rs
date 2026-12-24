//! PowerShell itself takes a script apart, so quoting and spelling tricks do not matter. It is only read here, never run.
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use dive_types::Value;
use parking_lot::Mutex;

use crate::gate::{Stop, aimed, no};
use crate::jobs::Cage;
use crate::place::{HOME, Places, isdir, join, place};

pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

// --- the reader -----------------------------------------------------------------
const PATIENCE: Duration = Duration::from_secs(20); // for one script
const WAKING: Duration = Duration::from_secs(150); // for PowerShell to start and to read something for the first time. On a PC that is busy or has just been started that can take a minute
const IDLE: Duration = Duration::from_secs(60); // how long the reader stays when nobody asks. It holds about 70 MB

/// One PowerShell that only ever parses. Each script comes in as data and is taken apart in a function of its own, so nothing of one is left for the next.
struct Reader {
    child: Child,
    ask: ChildStdin,
    told: Receiver<String>,
    count: u64,
    used: Instant,
    _cage: Cage, // so that it cannot outlive Dive
}
static READER: Mutex<Option<Reader>> = Mutex::new(None);

impl Reader {
    fn start() -> Option<Self> {
        let exe = std::path::Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let cage = Cage::new().ok()?;
        let mut child = Command::new(exe)
            .args(["-NoProfile", "-NonInteractive", "-Command", include_str!("parse.ps1")])
            .env_remove("PSModulePath") // the one of a newer PowerShell would load the wrong modules
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn().ok()?;
        let (Some(ask), Some(out)) = (child.stdin.take(), child.stdout.take()) else { return None };
        let (tell, told) = channel();
        let me = Self { child, ask, told, count: 0, used: Instant::now(), _cage: cage };
        me._cage.take(&me.child).ok()?;
        std::thread::spawn(move || BufReader::new(out).lines().map_while(|l| l.ok()).take_while(|l| tell.send(l.clone()).is_ok()).for_each(drop));
        std::thread::spawn(rest);
        me.told.recv_timeout(WAKING).ok().filter(|l| l == "ready")?;
        Some(me)
    }
    fn read(&mut self, script: &str) -> Option<String> {
        self.count += 1;
        writeln!(self.ask, "{} {}", self.count, STANDARD.encode(script)).and_then(|_| self.ask.flush()).ok()?;
        let line = self.told.recv_timeout(PATIENCE).ok()?;
        self.used = Instant::now();
        let (id, text) = line.split_once(' ')?;
        (id == self.count.to_string()).then(|| STANDARD.decode(text.trim()).ok())?.and_then(|b| String::from_utf8(b).ok())
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
/// Sends the reader away once it had nothing to do for a while.
fn rest() {
    loop {
        let left = match &*READER.lock() {
            Some(r) => IDLE.saturating_sub(r.used.elapsed()),
            None => return,
        };
        if left.is_zero() {
            *READER.lock() = None;
            return;
        }
        std::thread::sleep(left);
    }
}
/// Ends the reader now. One that is just starting or thinking is not waited for. Nobody has to call this: it goes by itself, and with Dive.
pub fn end_reader() {
    if let Some(mut reader) = READER.try_lock_for(Duration::from_secs(1)) {
        *reader = None;
    }
}

/// What a script consists of, or None when PowerShell cannot say.
pub fn parse(script: &str) -> Result<Option<Facts>, Stop> {
    // "using module" and DSC resources load code while a script is only being parsed
    let quiet = dive_types::re!(r"(?s)<#.*?#>|#[^\n]*|`").replace_all(script, "");
    let loads = dive_types::re!(r"(?i)\busing\s*(?:module|assembly)\b|import-dscresource");
    if loads.is_match(script).unwrap_or(true) || loads.is_match(&*quiet).unwrap_or(true) {
        return Ok(None);
    }
    let mut reader = READER.lock();
    if reader.as_mut().is_some_and(|r| r.child.try_wait().map_or(true, |end| end.is_some())) {
        *reader = None;
    }
    if reader.is_none() {
        *reader = Reader::start();
    }
    let (begun, used) = (Instant::now(), reader.as_ref().is_some_and(|r| r.count > 0));
    let mut json = reader.as_mut().and_then(|r| r.read(script));
    if json.is_none() && used && begun.elapsed() < PATIENCE { // it was ended just now, and that is not the fault of the script
        *reader = None;
        *reader = Reader::start();
        json = reader.as_mut().and_then(|r| r.read(script));
    }
    if json.is_none() || rule!(r"(?i)\bconfiguration\b").hit(script) {
        *reader = None; // it hangs or is gone, or it learned new keywords, which must not change how the next script is read
    }
    drop(reader);
    let Some(facts) = json.and_then(|j| serde_json::from_str::<Value>(&j).ok()) else { return Ok(None) };
    if facts["bad"] != 0 {
        return Ok(None);
    }
    Facts::from(&facts).map(Some).ok_or_else(|| Stop::Broke("TypeError".into()))
}

// --- what it told ---------------------------------------------------------------
/// One value in a script. kind: const, text, var, prop, index, block, list, run, param or other.
#[derive(Debug, Default)]
pub struct Node {
    kind: String,
    v: String,
    drive: bool,
    splat: bool,
    on: Option<Box<Node>>,
    value: Option<Box<Node>>,
    parts: Vec<Node>,
    written: String, // a part of a text, as it stands in it
    at: i64,         // where a variable stands in the script
}
#[derive(Debug)]
pub struct Run {
    pub name: String,
    op: String,
    args: Vec<Node>,
    before: String,
    at: i64,
    feed: Option<Node>,
}
#[derive(Debug)]
pub struct Facts {
    kinds: Vec<String>,
    pub runs: Vec<Run>,
    calls: Vec<(String, Option<Node>)>,
    types: Vec<String>,
    sets: Vec<(Option<Node>, Option<Node>, String)>,
    since: Vec<i64>, // for each of sets: where it ends when it happens for certain, or -1
    vars: Vec<Node>,
    files: Vec<Option<Node>>,
    ops: Vec<String>,
    says: Vec<Option<Node>>,
}
fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some(String::new()),
        v => v.as_str().map(Into::into),
    }
}
fn all<T>(v: &Value, f: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    match v {
        Value::Null => Some(vec![]),
        v => v.as_array()?.iter().map(f).collect(),
    }
}
impl Node {
    /// Some(None) is no value at all. None: it was nested too deep to be told.
    fn from(v: &Value) -> Option<Option<Node>> {
        if v.is_null() {
            return Some(None);
        }
        let mut n = Node { kind: v.get("k")?.as_str()?.into(), v: text_of(&v["v"])?, drive: v["q"] == true, splat: v["s"] == true, at: v["at"].as_i64().unwrap_or(-1), ..Default::default() };
        n.on = Node::from(&v["o"])?.map(Box::new);
        n.value = Node::from(&v["d"])?.map(Box::new);
        n.parts = match &*n.kind {
            "text" => all(&v["p"], |p| Some(Node { written: text_of(&p["x"])?, value: Node::from(&p["d"])?.map(Box::new), ..Default::default() }))?,
            "run" => all(&v["a"], |a| Some(Node::from(a)?.unwrap_or_default()))?,
            _ => all(&v["p"], |p| Some(Node::from(p)?.unwrap_or_default()))?,
        };
        Some(Some(n))
    }
    fn is(&self, kind: &str) -> bool {
        self.kind == kind
    }
}
impl Facts {
    fn from(f: &Value) -> Option<Self> {
        Some(Self {
            kinds: all(&f["kinds"], text_of)?,
            runs: all(&f["runs"], |r| {
                Some(Run { name: text_of(&r["n"])?, op: text_of(&r["op"])?, args: all(&r["a"], |a| Some(Node::from(a)?.unwrap_or_default()))?, before: text_of(&r["before"])?, at: r["i"].as_i64()?, feed: Node::from(&r["feed"])? })
            })?,
            calls: all(&f["calls"], |c| Some((text_of(&c["m"])?, Node::from(&c["o"])?)))?,
            types: all(&f["types"], text_of)?,
            sets: all(&f["sets"], |s| Some((Node::from(&s["t"])?, Node::from(&s["v"])?, text_of(&s["o"])?)))?,
            since: all(&f["sets"], |s| Some(s["e"].as_i64().unwrap_or(-1)))?,
            vars: all(&f["vars"], |v| Some(Node { v: text_of(&v["v"])?, drive: v["q"] == true, splat: v["s"] == true, ..Default::default() }))?,
            files: all(&f["files"], Node::from)?,
            ops: all(&f["ops"], text_of)?,
            says: all(&f["says"], |s| Node::from(&s["d"]))?,
        })
    }
}

// --- what is known to be harmless ------------------------------------------------
fn known(list: &str, name: &str) -> bool {
    list.split_ascii_whitespace().any(|w| w == name)
}
const NODES: &str = "ScriptBlock NamedBlock Pipeline Command CommandParameter CommandExpression StringConstant Constant ExpandableString Variable Member InvokeMember ArrayLiteral Array Paren Sub StatementBlock Binary Unary \
    Hashtable Index AssignmentStatement IfStatement ForEachStatement ForStatement Type TypeConstraint Convert FileRedirection MergingRedirection SwitchStatement BreakStatement ContinueStatement TryStatement CatchClause";
const TYPES: &str = "int int32 int64 long double decimal float string datetime timespan math bool array object hashtable ordered pscustomobject regex version cultureinfo io.path system.io.path text.encoding system.text.encoding system.math string[] int[] object[]";
const METHODS: &str = "tostring split trim trimstart trimend substring startswith endswith contains toupper tolower adddays addhours addminutes addmonths addyears addseconds subtract padleft \
    padright indexof lastindexof containskey round floor ceiling max min abs sqrt pow truncate parse parseexact isnullorempty isnullorwhitespace join format getfilename \
    getfilenamewithoutextension getextension getdirectoryname equals compareto match matches ismatch escape add getenumerator tolongdatestring toshortdatestring tolocaltime touniversaltime";
const ENV: &str = "userprofile homepath homedrive temp tmp appdata localappdata programdata programfiles programfiles(x86) public computername systemroot windir systemdrive onedrive path os processor_architecture number_of_processors";
const ALIAS: &str = "ls=get-childitem dir=get-childitem gci=get-childitem gi=get-item cat=get-content gc=get-content type=get-content select=select-object where=where-object ?=where-object \
    %=foreach-object foreach=foreach-object sort=sort-object measure=measure-object group=group-object ft=format-table fl=format-list echo=write-output write=write-output pwd=get-location \
    gl=get-location ps=get-process gps=get-process gsv=get-service sls=select-string sleep=start-sleep gp=get-itemproperty gm=get-member diff=compare-object compare=compare-object \
    md=new-item mkdir=new-item ni=new-item sc=set-content ac=add-content epcsv=export-csv ipcsv=import-csv cp=copy-item copy=copy-item cpi=copy-item gcim=get-ciminstance rvpa=resolve-path h=get-history";
/// these change nothing and read no files
/// How the fields begin that change a file, a drive or a running program when they are set, and the ways around their names: $f.PSObject.Properties['IsReadOnly'].Value
const REAL_FIELDS: &str = "attributes creationtime lastaccesstime lastwritetime isreadonly unixfilemode linktarget volumelabel priority processoraffinity maxworkingset minworkingset enableraisingevents synchronizingobject startinfo idealprocessor \
    accesscontrol currentlocation psobject psbase psadapted psextended properties members value";
const PURE: &str = "select-object where-object foreach-object sort-object measure-object group-object format-table format-list format-wide out-string out-null write-output write-host compare-object get-unique get-member get-date get-random get-culture \
    new-timespan convertto-json convertfrom-json convertto-csv convertfrom-csv convertto-html get-location get-process get-service get-volume get-psdrive get-disk get-physicaldisk get-partition get-computerinfo get-timezone \
    get-ciminstance start-sleep split-path join-path get-hotfix get-netadapter get-printer";
const LISTS: &str = "get-childitem get-item test-path resolve-path get-filehash get-itemproperty get-itempropertyvalue"; // names, sizes and dates
const READS: &str = "get-content select-string import-csv"; // what is in a file
const WRITES: &str = "set-content add-content out-file export-csv new-item copy-item";
const WITH_WORDS: &str = "filter include exclude encoding itemtype type pattern delimiter value inputobject algorithm head totalcount first tail last context depth width erroraction ea name attributes culture header";
const SWITCHES: &str = "recurse file directory force raw hidden append notypeinformation nonewline nti wait readonly system asbytestream simplematch casesensitive quiet list useculture allmatches notmatch";
const PATHS: [&str; 6] = ["path", "literalpath", "filepath", "destination", "psp", "lp"];
rules! {
    REGISTRY = r"(?i)\A(?:registry::)?hk(?:lm|cu|ey_local_machine|ey_current_user):?\\software\\(?:wow6432node\\)?microsoft\\(?:windows\\currentversion\\uninstall|windows nt\\currentversion$)";
    CIM = r"(?i)\A(?:(?:cim|win32)_(?:operatingsystem|computersystem|processor|logicaldisk|diskdrive|videocontroller|physicalmemory|baseboard|bios|battery|desktopmonitor|networkadapter|sounddevice|printer|timezone))\z";
    REMOTE = r"(?i)\A(?:comp|cn$|cim|cred|sess|conn|uri|query$|name(?:space)$|includeuser)";
    PROVIDER = r"\A\w{2,}:";
}
fn wild(path: &str) -> bool {
    path.contains(['*', '?', '['])
}

/// The options of the commands that take paths, from PowerShell 5.1 itself: name, ! for a switch, =other names, @position. What is not here, a shortened name included, is asked about.
const OPTIONS: &str = "\
get-childitem Path@0 LiteralPath=PSPath Filter@1 Include Exclude Recurse!=s Depth Force! Name! Attributes FollowSymlink! Directory!=ad=d File!=af Hidden!=ah=h ReadOnly!=ar System!=as
get-item Path@0 LiteralPath=PSPath Filter Include Exclude Force! Stream
test-path Path@0 LiteralPath=PSPath Filter Include Exclude PathType=Type IsValid! OlderThan NewerThan
resolve-path Path@0 LiteralPath=PSPath Relative!
get-filehash Path@0 LiteralPath=PSPath Algorithm
get-itemproperty Path@0 LiteralPath=PSPath Name=PSProperty@1 Filter Include Exclude
get-itempropertyvalue Path@0 LiteralPath=PSPath Name=PSProperty@1 Filter Include Exclude
get-content Path@0 LiteralPath=PSPath ReadCount TotalCount=First=Head Tail=Last Filter Include Exclude Force! Delimiter Wait! Raw! Encoding Stream AsByteStream!
select-string Pattern@0 Path@1 LiteralPath=PSPath InputObject SimpleMatch! CaseSensitive! Quiet! List! Include Exclude NotMatch! AllMatches! Encoding Context Culture
import-csv Path@0 LiteralPath=PSPath Delimiter@1 UseCulture! Header Encoding
set-content Path@0 LiteralPath=PSPath Value@1 PassThru! Filter Include Exclude Force! WhatIf!=wi Confirm!=cf NoNewline! Encoding Stream AsByteStream!
add-content Path@0 LiteralPath=PSPath Value@1 PassThru! Filter Include Exclude Force! WhatIf!=wi Confirm!=cf NoNewline! Encoding Stream AsByteStream!
out-file FilePath@0 LiteralPath=PSPath Encoding@1 Append! Force! NoClobber!=NoOverwrite Width NoNewline! InputObject WhatIf!=wi Confirm!=cf
export-csv Path@0 LiteralPath=PSPath Delimiter@1 InputObject Force! NoClobber!=NoOverwrite Encoding Append! UseCulture! NoTypeInformation!=NTI WhatIf!=wi Confirm!=cf
new-item Path@0 ItemType=Type Value=Target Force! WhatIf!=wi Confirm!=cf
copy-item Path@0 LiteralPath=PSPath Destination@1 Container! Force! Filter Include Exclude Recurse! PassThru! WhatIf!=wi Confirm!=cf";
const EVERYWHERE: &str = "Verbose!=vb Debug!=db ErrorAction=ea WarningAction=wa InformationAction=infa OutBuffer=ob";
/// Options that reach another computer, or that put a value into a variable behind the back of the script.
const NEVER: [&str; 17] = ["computername", "cimsession", "session", "credential", "connectionuri", "cn", "outvariable", "ov", "errorvariable", "ev", "warningvariable", "wv", "informationvariable", "iv", "pipelinevariable", "pv", "storagesubsystem"];

/// `i`ex` as PowerShell reads it, and every curly quote and long dash as the plain one it stands for. None when nothing changes.
pub(crate) fn spelled_out(script: &str) -> Option<String> {
    script.contains(['`', '‘', '’', '‚', '‛', '“', '”', '„', '–', '—', '―']).then(|| {
        let flat = script.replace("`\r\n", " ").replace("`\n", " ").replace('`', "");
        flat.chars().map(|c| match c {
            '‘' | '’' | '‚' | '‛' => '\'',
            '“' | '”' | '„' => '"',
            '–' | '—' | '―' => '-',
            c => c,
        }).collect()
    })
}

/// What is in the way of an unasked run.
pub(crate) enum Way {
    /// Not proven harmless, for this reason. It is asked.
    Doubt(String),
    Stop(Stop),
}
impl From<Stop> for Way {
    fn from(s: Stop) -> Self {
        Way::Stop(s)
    }
}
type Way_<T = ()> = Result<T, Way>;
fn doubt<T>(why: impl Into<String>) -> Way_<T> {
    Err(Way::Doubt(why.into()))
}

/// Tries to prove that a script only looks, or only writes into the job's own folders.
pub(crate) struct Script<'a> {
    f: &'a Facts,
    cwd: &'a str,
    folders: &'a mut Places,
    values: HashMap<String, Vec<Option<&'a Node>>>,
    since: HashMap<String, i64>,
    exact: bool,
}
impl<'a> Script<'a> {
    pub fn new(f: &'a Facts, cwd: &'a str, folders: &'a mut Places) -> Self {
        let mut values: HashMap<_, Vec<_>> = HashMap::new();
        let mut since = HashMap::new();
        for ((target, value, op), end) in f.sets.iter().zip(&f.since) {
            if let Some(t) = target.as_ref().filter(|t| t.is("var")) {
                values.entry(t.v.to_lowercase()).or_default().push(value.as_ref().filter(|_| op == "Equals"));
                since.insert(t.v.to_lowercase(), *end);
            }
        }
        Self { f, cwd, folders, values, since, exact: false }
    }
    /// First every rule of the Python version. What passes them is looked at again, more closely.
    pub fn check(&mut self) -> Way_ {
        self.as_before()?;
        self.exact = true;
        self.closer()
    }

    /// The text a value certainly has, or None.
    fn text(&self, d: Option<&Node>, deep: u32) -> Option<String> {
        let d = d.filter(|_| deep <= 8)?;
        match &*d.kind {
            "const" => Some(d.v.clone()),
            "var" if !d.splat => {
                let name = d.v.to_lowercase();
                if d.drive {
                    return name.strip_prefix("env:").filter(|n| known(ENV, n)).and_then(|n| std::env::var(n).ok());
                }
                match self.values.get(&name) {
                    None if name == "home" => Some(HOME.clone()),
                    None if name == "pwd" => Some(self.cwd.into()),
                    // set later, or only maybe: until then it is empty, and "$p\x" is \x
                    Some(_) if self.exact && !self.since.get(&name).is_some_and(|&end| end >= 0 && end <= d.at) => None,
                    Some(told) if told.len() == 1 => self.text(told[0], deep + 1),
                    _ => None,
                }
            }
            "text" if !self.exact => d.parts.iter().try_fold(d.v.clone(), |out, p| Some(out.replace(&p.written, &self.text(p.value.as_deref(), deep + 1)?))),
            "text" => {
                // one after the other, where each really stands: "$a$ab" is not "$a" twice. A $ too many was written with a backtick, and then nobody knows which is which
                if d.v.matches('$').count() != d.parts.iter().map(|p| p.written.matches('$').count()).sum::<usize>() {
                    return None;
                }
                let (mut out, mut rest) = (String::new(), &*d.v);
                for p in &d.parts {
                    let (before, after) = rest.split_once(&*p.written)?;
                    out += before;
                    out += &self.text(p.value.as_deref(), deep + 1)?;
                    rest = after;
                }
                Some(out + rest)
            }
            "run" if d.v.eq_ignore_ascii_case("join-path") => {
                if d.parts.iter().any(|a| a.is("param") && !matches!(&*a.v.to_lowercase(), "path" | "childpath")) {
                    return None;
                }
                let value = |a: &Node| self.text(a.value.as_deref().filter(|_| a.is("param")).or(Some(a)), deep + 1);
                let mut parts: Vec<Option<String>> = d.parts.iter().filter(|a| !a.is("param") || a.value.is_some()).map(value).collect();
                if self.exact && d.parts.first().is_some_and(|a| a.is("param") && a.v.eq_ignore_ascii_case("childpath")) {
                    parts.reverse();
                }
                match &parts[..] {
                    [Some(_), Some(b)] if self.exact && (b.starts_with(['\\', '/']) || b.contains(':')) => None, // PowerShell puts these behind the first one, Python in its place
                    [Some(a), Some(b)] => Some(join(a, b)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// (parameter, text or None, the value) for every value that may be a path: all that is not known to be something else.
    fn paths<'n>(&self, args: &'n [Node], first: usize) -> Vec<(String, Option<String>, &'n Node)> {
        let (mut out, mut owner, mut n) = (vec![], None, 0);
        for a in args {
            let mut a = a;
            if a.is("param") {
                owner = Some(a.v.to_lowercase());
                match &a.value {
                    Some(v) => a = v,
                    None => continue,
                }
            }
            let mut here = owner.take();
            if let Some(h) = &here
                && (known(WITH_WORDS, h) || !PATHS.iter().any(|x| x.starts_with(h.as_str())))
            {
                if !known(SWITCHES, h) {
                    continue;
                }
                here = None; // a switch takes no value, so this one stands on its own
            }
            let here = here.filter(|h| !h.is_empty()).unwrap_or_else(|| {
                n += 1;
                if n <= first { "" } else { "more" }.into()
            });
            for part in if a.is("list") { &a.parts[..] } else { std::slice::from_ref(a) } {
                out.push((here.clone(), self.text(Some(part), 0), part));
            }
        }
        out
    }

    /// Whether an unknown value at least comes from a listing: $_.FullName, $file.
    fn dynamic(&self, d: &Node) -> bool {
        let mut d = Some(d);
        while let Some(x) = d.filter(|x| x.is("prop") || x.is("index")) {
            d = x.on.as_deref();
        }
        let Some(d) = d.filter(|d| d.is("var") && !d.drive && !d.splat) else { return false };
        let name = d.v.to_lowercase();
        name == "_" || name == "psitem" || self.values.get(&name).is_some_and(|vs| vs.iter().all(|v| v.is_some_and(|v| matches!(&*v.kind, "other" | "run" | "prop" | "index"))))
    }

    fn as_before(&mut self) -> Way_ {
        let f = self.f;
        if let Some(odd) = f.kinds.iter().filter(|k| !known(NODES, k)).min() {
            return doubt(format!("it uses {odd}"));
        }
        for v in &f.vars {
            let name = v.v.to_lowercase();
            if v.splat || v.drive && !name.strip_prefix("env:").is_some_and(|n| known(ENV, n)) || ["psdefault", "executioncontext", "pscmdlet", "host"].iter().any(|p| name.starts_with(p)) {
                return doubt(format!("it uses ${}", v.v));
            }
        }
        if let Some(t) = f.types.iter().find(|t| !known(TYPES, &t.to_lowercase())) {
            return doubt(format!("it uses [{t}]"));
        }
        for (target, _, op) in &f.sets {
            let mut t = target.as_ref();
            if t.is_some_and(|t| t.is("index")) {
                t = t.and_then(|t| t.on.as_deref());
            }
            if !t.is_some_and(|t| t.is("var") && !t.drive || self.own_field(t)) || !matches!(&**op, "Equals" | "PlusEquals" | "MinusEquals" | "MultiplyEquals" | "DivideEquals") {
                return doubt("it changes something that is not its own");
            }
        }
        for (m, on) in &f.calls {
            let name = m.to_lowercase();
            let on_text = on.as_ref().is_some_and(|o| matches!(&*o.kind, "const" | "text") || o.is("prop") && matches!(&*o.v.to_lowercase(), "name" | "basename" | "extension" | "fullname" | "directoryname"));
            if name == "replace" && on_text {
                continue; // on a text. On a file it would overwrite another file
            }
            if !known(METHODS, &name) {
                return doubt(format!("it calls {}()", if m.is_empty() { "something unnamed" } else { m }));
            }
        }
        for to in &f.files {
            if !to.as_ref().is_some_and(|t| t.is("var") && t.v.eq_ignore_ascii_case("null")) {
                self.writes(self.text(to.as_ref(), 0))?;
            }
        }
        f.runs.iter().try_for_each(|r| self.run(r))
    }

    /// A field of an object the script holds in a variable, as a script that adds up totals has it: $sum[$r.Region].Total += 1. What a file or a program lets one set reaches past the script.
    fn own_field(&self, mut t: &Node) -> bool {
        while t.is("prop") || t.is("index") {
            let real = t.is("prop") && (REAL_FIELDS.split_ascii_whitespace().any(|w| t.v.to_lowercase().starts_with(w)) || !t.v.starts_with(char::is_alphabetic) || !t.v.chars().all(|c| c.is_alphanumeric() || c == '_'));
            match t.on.as_deref().filter(|_| !real) {
                Some(on) => t = on,
                None => return false,
            }
        }
        t.is("var") && !t.drive && !t.splat && self.values.get(&t.v.to_lowercase()).is_some_and(|v| !v.is_empty())
    }

    fn writes(&mut self, path: Option<String>) -> Way_ {
        let outside = || doubt("it writes outside its folder");
        let Some(path) = path.filter(|p| !wild(p)) else { return outside() };
        if self.folders.strange(&place(&path, self.cwd)?).is_some() { outside() } else { Ok(()) }
    }

    fn run(&mut self, r: &Run) -> Way_ {
        let name = plain_name(&r.name);
        let args = &r.args;
        if r.op != "Unknown" || name.is_empty() {
            return doubt("it starts something whose name is not plain");
        }
        if ![PURE, LISTS, READS, WRITES].iter().any(|l| known(l, &name)) {
            return doubt(format!("it uses {}", r.name));
        }
        let given = |f: &dyn Fn(&str) -> bool| args.iter().any(|a| a.is("param") && f(&a.v.to_lowercase()));
        if given(&|p| REMOTE.hit(p) && !(name == "get-ciminstance" && matches!(p, "classname" | "class")) || matches!(&*name, "get-process" | "get-service" | "get-hotfix") && "computername".starts_with(p)) {
            return doubt(format!("it uses a special option of {}", r.name));
        }
        if name == "foreach-object" && args.iter().any(|a| !matches!(&*a.kind, "block" | "param") || a.is("param") && !matches!(&*a.v.to_lowercase(), "process" | "begin" | "end")) {
            return doubt("it calls a member by name"); // Get-ChildItem | ForEach-Object Delete
        }
        if name == "get-ciminstance" {
            let told: Vec<_> = args.iter().filter(|a| !a.is("param") || a.value.is_some()).map(|a| self.text(if a.is("param") { a.value.as_deref() } else { Some(a) }, 0)).collect();
            if told.len() != 1 || !told[0].as_deref().is_some_and(|c| CIM.surely(c)) {
                return doubt("it asks Windows for something unusual");
            }
        }
        if known(LISTS, &name) {
            for (_, path, d) in self.paths(args, 1) {
                match path {
                    Some(path) => self.looks(&path)?,
                    None if !self.dynamic(d) => return doubt("a path in it is put together while it runs"),
                    None => {}
                }
            }
        } else if known(READS, &name) {
            let sls = name == "select-string";
            let mut told = self.paths(args, if sls { 2 } else { 1 });
            if sls && !told.iter().any(|t| matches!(&*t.0, "path" | "literalpath" | "psp" | "lp")) && !given(&|p| p.starts_with("pat")) {
                told.retain(|t| t.0 == "more");
            }
            if told.is_empty() {
                let before = plain_name(&r.before);
                if matches!(&*r.before, "value" | "") || before == "get-content" || known(PURE, &before) && !matches!(&*before, "select-object" | "where-object" | "sort-object" | "foreach-object") {
                    return Ok(()); // it searches text that is there already
                }
                return Ok(no("Reading files through a pipeline is not possible here. Use Read for a file and Grep to search many, or name each file with its full path")?);
            }
            for (_, path, _) in told {
                let Some(path) = path.filter(|p| !wild(p)) else {
                    return Ok(no("Use Read for a file and Grep to search many files. In PowerShell, name each file with its full literal path")?);
                };
                if PROVIDER.hit(&path) {
                    return doubt("it reads something that is not a file");
                }
                place(&path, self.cwd)?;
            }
        } else if known(WRITES, &name) {
            let copy = name == "copy-item";
            let mut told = self.paths(args, if copy { 2 } else { 1 });
            told.retain(|t| copy || t.0 != "more");
            if given(&|p| matches!(p, "name" | "n" | "tosession" | "fromsession" | "container")) || told.is_empty() {
                return doubt("where it writes is not plain");
            }
            let kind = args.iter().enumerate().find(|(_, a)| a.is("param") && matches!(&*a.v.to_lowercase(), "itemtype" | "type" | "it"));
            let kind = kind.map_or(Some("file".into()), |(i, a)| self.text(a.value.as_deref().or(args.get(i + 1)), 0)).unwrap_or_default();
            if name == "new-item" && !matches!(&*kind.to_lowercase(), "file" | "directory" | "dir" | "d" | "f") {
                return doubt("it makes a link");
            }
            if copy {
                let Some(to) = told.iter().position(|t| t.0.starts_with("dest")).or((told.len() == 2).then_some(1)) else { return doubt("where it copies to is not plain") };
                for (_, t) in told.iter().enumerate().filter(|(i, _)| *i != to) {
                    let plain = match t.1.as_deref().filter(|p| !wild(p)) {
                        Some(p) => !isdir(&place(p, self.cwd)?.full),
                        None => false,
                    };
                    if !plain {
                        return doubt("what it copies is not plain");
                    }
                }
                told = vec![told.swap_remove(to)];
            }
            for (_, path, _) in told {
                if name == "new-item" && kind.to_lowercase().starts_with('d') && path.as_deref().is_some_and(|p| self.is_there(p)) { continue }
                self.writes(path)?;
            }
        }
        Ok(())
    }

    /// Making a folder that is there already does nothing.
    fn is_there(&self, folder: &str) -> bool {
        !wild(folder) && place(folder, self.cwd).is_ok_and(|p| p.also.is_empty() && isdir(&p.full))
    }
    fn looks(&self, path: &str) -> Way_ {
        if path.contains('[') {
            return doubt("a path in it is not plain"); // aut[h].json would get past the list of protected names
        }
        if PROVIDER.hit(path) {
            if !REGISTRY.surely(path) || self.exact && path.contains("..") {
                return doubt("it looks into something that is not a folder");
            }
        } else {
            if self.exact && aimed(path) {
                return doubt("a path in it is not plain");
            }
            place(path, self.cwd)?;
        }
        Ok(())
    }

    // --- the closer look: how PowerShell itself hands out the values, and where a value can come from without being seen
    fn closer(&mut self) -> Way_ {
        let f = self.f;
        if let Some(v) = f.vars.iter().find(|v| v.v.contains(':') && !v.drive) {
            return doubt(format!("it uses ${}", v.v)); // $global:x is $x under another name
        }
        if f.ops.iter().any(|o| o == "As") {
            return doubt("it turns a text into something else"); // 'C:\a.txt' -as 'IO.FileInfo'
        }
        if f.ops.iter().any(|o| o == "SwitchFile") {
            return doubt("it reads something that is not named in it"); // switch -File opens the file itself
        }
        if self.has("Hashtable") && f.calls.iter().any(|c| c.0.eq_ignore_ascii_case("replace") && c.1.as_ref().is_some_and(|o| o.is("prop"))) {
            return doubt("it calls Replace()"); // a made-up object may hold a file under a harmless name
        }
        for to in f.files.iter().flatten().filter(|t| !(t.is("var") && t.v.eq_ignore_ascii_case("null"))) {
            self.writes(self.text(Some(to), 0))?;
        }
        f.runs.iter().try_for_each(|r| self.closer_run(r))
    }
    fn has(&self, kind: &str) -> bool {
        self.f.kinds.iter().any(|k| k == kind)
    }
    /// Whether the script makes objects of its own, whose properties PowerShell would take for options of the next command.
    fn makes_objects(&self) -> bool {
        self.has("Hashtable") || self.f.runs.iter().any(|r| matches!(&*plain_name(&r.name), "convertfrom-json" | "convertfrom-csv" | "import-csv"))
    }

    fn closer_run(&mut self, r: &Run) -> Way_ {
        let name = plain_name(&r.name);
        let special = || doubt(format!("it uses a special option of {}", r.name));
        if known(PURE, &name) {
            let short = |p: &str, long: &[&str]| long.iter().any(|l| l.starts_with(p));
            for a in r.args.iter().filter(|a| a.is("param")) {
                let p = a.v.to_lowercase();
                if short(&p, &NEVER) || matches!(&*name, "join-path" | "split-path") && short(&p, &["resolve"]) {
                    return special();
                }
                if name == "get-volume" && short(&p, &["filepath"]) {
                    return special();
                }
            }
            if known("get-volume get-printer get-disk get-partition get-physicaldisk get-psdrive", &name) {
                for a in &r.args {
                    let v = if a.is("param") { a.value.as_deref() } else { Some(a) };
                    if v.is_some_and(|v| self.text(Some(v), 0).is_none_or(|t| t.starts_with(['\\', '/']))) {
                        return doubt("it reaches another computer"); // Get-Printer \\server\x
                    }
                }
            }
            if r.at > 0 && self.makes_objects() && known("get-process get-service get-volume get-disk get-physicaldisk get-partition get-ciminstance get-hotfix get-netadapter get-printer get-computerinfo", &name) {
                return special();
            }
            return Ok(());
        }
        let bound = bind(&name, r)?;
        let paths: Vec<&Node> = ["Path", "LiteralPath", "FilePath"].iter().filter_map(|p| bound.get(p)).flat_map(|d| if d.is("list") { d.parts.iter().collect() } else { vec![*d] }).collect();
        let made = || doubt("a path in it is put together while it runs");
        if known(LISTS, &name) {
            if paths.is_empty() && r.at > 0 && !self.from_listing() {
                return made();
            }
            for d in paths {
                match self.text(Some(d), 0) {
                    Some(p) => self.looks(&p)?,
                    None if self.dynamic(d) && self.harmless_props(d) && self.from_listing() => {}
                    None => return made(),
                }
            }
        } else if known(READS, &name) {
            if paths.is_empty() {
                let text = match (name == "select-string", bound.get("InputObject")) {
                    (true, Some(d)) => self.only_text(Some(d), 0),
                    (true, None) => r.at == 0 || self.only_text(r.feed.as_ref(), 0),
                    _ => false,
                };
                return if text { Ok(()) } else { doubt("it reads something that is not named in it") };
            }
            for d in paths {
                match self.text(Some(d), 0).filter(|p| !PROVIDER.hit(p)) {
                    Some(p) if wild(&p) => return Ok(no("Use Read for a file and Grep to search many files. In PowerShell, name each file with its full literal path")?),
                    Some(p) => drop(place(&p, self.cwd)?),
                    None => return made(),
                }
            }
        } else {
            if paths.is_empty() {
                return doubt("where it writes is not plain");
            }
            if name == "new-item" && r.at > 0 {
                return doubt("where it writes is not plain"); // a Name or an ItemType would come through the pipeline
            }
            if name == "new-item" && let Some(kind) = bound.get("ItemType") && !self.text(Some(kind), 0).is_some_and(|k| matches!(&*k.to_lowercase(), "file" | "directory")) {
                return doubt("it makes a link");
            }
            let mut to = paths;
            if name == "copy-item" {
                for d in &to {
                    match self.text(Some(d), 0).filter(|p| !wild(p)) {
                        Some(p) if !isdir(&place(&p, self.cwd)?.full) => {}
                        _ => return doubt("what it copies is not plain"),
                    }
                }
                to = bound.get("Destination").copied().into_iter().collect();
                if to.is_empty() {
                    return doubt("where it copies to is not plain");
                }
            }
            let folder = name == "new-item" && bound.get("ItemType").and_then(|k| self.text(Some(k), 0)).is_some_and(|k| k.to_lowercase().starts_with('d'));
            for d in to {
                if folder && self.text(Some(d), 0).is_some_and(|p| self.is_there(&p)) { continue }
                self.writes(self.text(Some(d), 0))?;
            }
        }
        Ok(())
    }

    /// Whether a value is text for certain. A file that comes through a pipeline would be opened and searched.
    fn only_text(&self, d: Option<&Node>, deep: u32) -> bool {
        let Some(d) = d.filter(|_| deep < 8) else { return false };
        match &*d.kind {
            "const" | "text" => true,
            "list" => d.parts.iter().all(|p| self.only_text(Some(p), deep + 1)),
            "other" if d.v == "each" => self.only_text(d.on.as_deref(), deep + 1),
            "var" => !d.drive && self.values.get(&d.v.to_lowercase()).is_some_and(|vs| vs.iter().all(|v| self.only_text(*v, deep + 1))),
            "run" => matches!(&*plain_name(&d.v), "get-content" | "out-string" | "convertto-json" | "convertto-csv" | "convertto-html" | "format-table" | "format-list" | "get-process" | "get-service" | "get-date" | "get-psdrive" | "get-ciminstance" | "get-computerinfo"),
            // these always give text. A comparison gives back what it compared, a listing for example
            "other" => d.v == "Binary" && self.f.ops.iter().all(|o| matches!(&**o, "Join" | "Format" | "Isplit" | "Csplit" | "Ireplace" | "Creplace")),
            _ => false,
        }
    }
    fn harmless_props(&self, d: &Node) -> bool {
        match &*d.kind {
            "prop" => fine_prop(&d.v) && d.on.as_deref().is_some_and(|o| self.harmless_props(o)),
            "index" => d.on.as_deref().is_some_and(|o| self.harmless_props(o)),
            _ => true,
        }
    }
    /// Whether every path that is only known while it runs can only come out of a listing. A script that puts text together, reads text from somewhere or makes objects could
    /// make any path that way, one on another computer included, and just asking for that path would carry something there.
    fn from_listing(&self) -> bool {
        const FINE: &str = "where-object foreach-object sort-object select-object measure-object group-object format-table format-list format-wide out-string out-null get-unique get-process convertto-json convertto-csv";
        const COMPARE: &str = "Ieq Ine Ige Igt Ilt Ile Ilike Inotlike Imatch Inotmatch Icontains Inotcontains Iin Inotin Ceq Cne Cge Cgt Clt Cle Clike Cnotlike Cmatch Cnotmatch Ccontains Cnotcontains Cin Cnotin And Or Xor Is IsNot Divide Minus \
            Not Exclaim PlusPlus MinusMinus PostfixPlusPlus PostfixMinusMinus";
        let f = self.f;
        f.kinds.iter().all(|k| !matches!(&**k, "Hashtable" | "ExpandableString" | "InvokeMember" | "Convert"))
            && f.ops.iter().all(|o| known(COMPARE, o))
            && f.runs.iter().all(|r| {
                let name = plain_name(&r.name);
                let short = |a: &Node, long: &str| a.is("param") && long.starts_with(&a.v.to_lowercase());
                (known(LISTS, &name) && name != "get-itempropertyvalue" || known(FINE, &name))
                    && !r.args.iter().any(|a| short(a, "inputobject"))
                    && r.args.iter().position(|a| name == "select-object" && short(a, "expandproperty")).is_none_or(|i| r.args[i].value.as_deref().or(r.args.get(i + 1)).is_some_and(|d| d.is("const") && fine_prop(&d.v)))
            })
            && f.vars.iter().all(|v| v.drive || matches!(&*v.v.to_lowercase(), "_" | "psitem" | "true" | "false" | "null" | "home" | "pwd") || self.values.contains_key(&v.v.to_lowercase()))
            && f.says.iter().all(|d| d.as_ref().is_some_and(|d| self.leads_on(d)))
            && f.sets.iter().all(|(_, v, op)| op == "Equals" && v.as_ref().is_some_and(|v| self.leads_on(v) && v.on.as_deref().is_none_or(|o| self.leads_on(o))))
    }
    /// Whether a value is no way out: every text that stands in the script has to be a path it may look at, because nothing here can put two of them together.
    fn leads_on(&self, d: &Node) -> bool {
        match &*d.kind {
            "const" => self.looks(&d.v).is_ok(),
            "list" => d.parts.iter().all(|p| self.leads_on(p)),
            "text" | "block" => false,
            _ => self.harmless_props(d),
        }
    }
}
/// $_.FullName leads where the listing leads. $_.VersionInfo.Comments leads wherever the maker of the file wants.
fn fine_prop(name: &str) -> bool {
    known("fullname name pspath psparentpath pschildname directoryname directory parent root path providerpath basename extension psiscontainer length exists lastwritetime creationtime lastaccesstime attributes isreadonly mode count hash sum group", &name.to_lowercase())
}
fn plain_name(name: &str) -> String {
    let name = name.to_lowercase();
    ALIAS.split_ascii_whitespace().filter_map(|a| a.rsplit_once('=')).find(|a| a.0 == name).map_or(name.clone(), |a| a.1.into())
}

/// Which value belongs to which option, as PowerShell deals them out: those with a name first, the others by position to the options still free.
fn bind<'n>(name: &str, r: &'n Run) -> Way_<HashMap<&'static str, &'n Node>> {
    static ALL: std::sync::LazyLock<HashMap<&str, Vec<(&str, bool, Vec<String>, Option<usize>)>>> = std::sync::LazyLock::new(|| {
        let option = |w: &'static str| {
            let (w, at) = w.split_once('@').map_or((w, None), |(w, at)| (w, at.parse().ok()));
            let mut names = w.split('=');
            let first = names.next().unwrap_or("");
            let plain = first.trim_end_matches('!');
            (plain, first.ends_with('!'), std::iter::once(plain).chain(names).map(|n| n.to_lowercase()).collect(), at)
        };
        OPTIONS.lines().filter_map(|l| l.split_once(' ')).map(|(n, rest)| (n, rest.split(' ').chain(EVERYWHERE.split(' ')).map(option).collect())).collect()
    });
    let special = || doubt(format!("it uses a special option of {}", r.name));
    let Some(options) = ALL.get(name) else { return special() };
    let (mut out, mut free, mut seen, mut i) = (HashMap::new(), vec![], HashSet::new(), 0);
    while let Some(a) = r.args.get(i) {
        i += 1;
        if !a.is("param") {
            if a.is("const") && a.v == "--" {
                return special(); // after it everything counts by position
            }
            free.push(a);
            continue;
        }
        let p = a.v.to_lowercase();
        let Some((plain, switch, ..)) = options.iter().find(|o| o.2.contains(&p)) else { return special() };
        if !seen.insert(*plain) {
            return special();
        }
        if *switch {
            if a.value.is_some() {
                return special();
            }
            continue;
        }
        let value = match &a.value {
            Some(v) => v,
            None => {
                i += 1;
                match r.args.get(i - 1).filter(|v| !v.is("param")) {
                    Some(v) => v,
                    None => return special(),
                }
            }
        };
        out.insert(*plain, value);
    }
    // a literal path takes the place of the plain one
    let taken = |out: &HashMap<&str, &Node>, n: &str| out.contains_key(n) || matches!(n, "Path" | "FilePath") && out.contains_key("LiteralPath");
    let mut by_place: Vec<_> = options.iter().filter_map(|o| o.3.map(|at| (at, o.0))).collect();
    by_place.sort();
    let mut open = by_place.into_iter().map(|p| p.1).filter(|n| !taken(&out, n)).collect::<Vec<_>>().into_iter();
    for a in free {
        match open.next() {
            Some(n) => out.insert(n, a),
            None => return special(),
        };
    }
    if out.contains_key("Path") && out.contains_key("LiteralPath") {
        return special();
    }
    Ok(out)
}
