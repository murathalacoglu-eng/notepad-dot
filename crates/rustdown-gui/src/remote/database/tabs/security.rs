//! Per-connection security workspace. Only explicit grants visible to the current login.
use super::*;
mod layout;

#[derive(Default, Clone)]
struct Delta {
    add: Vec<String>,
    remove: Vec<String>,
    delegate: bool,
}
type Scope = Option<usize>;
type GrantRow = (String, usize, &'static str, bool);

#[derive(Default)]
pub(super) struct Security {
    users: Grid,
    targets: Grid,
    grants: Grid,
    roles: Grid,
    selected: Option<usize>,
    target: Option<usize>,
    section: usize,
    search: String,
    filter: String,
    summary_cache: Option<Arc<Vec<GrantRow>>>,
    edits: BTreeMap<Scope, Delta>,
    assigned: BTreeMap<Scope, BTreeMap<String, bool>>,
    expanded: BTreeSet<String>,
    requested: Option<Object>,
    only_assigned: bool,
    reveal: bool,
    selected_grant: Option<(Scope, String)>,
    loaded: bool,
    pub(super) review: Option<String>,
    lookup: BTreeMap<(String, String), usize>,
}
pub(in crate::remote::database) fn queries(e: Engine) -> Vec<String> {
    let sql = if e.mysql() {
        [
            "SELECT User,Host,ssl_type,plugin,max_connections,max_questions,max_updates,max_user_connections FROM mysql.user ORDER BY Host,User",
            "SELECT SCHEMA_NAME,'','' FROM information_schema.SCHEMATA UNION ALL SELECT TABLE_SCHEMA,TABLE_NAME,TABLE_TYPE FROM information_schema.TABLES ORDER BY 1,2",
            "SELECT GRANTEE,'','',PRIVILEGE_TYPE,IS_GRANTABLE FROM information_schema.USER_PRIVILEGES UNION ALL SELECT GRANTEE,TABLE_SCHEMA,'',PRIVILEGE_TYPE,IS_GRANTABLE FROM information_schema.SCHEMA_PRIVILEGES UNION ALL SELECT GRANTEE,TABLE_SCHEMA,TABLE_NAME,PRIVILEGE_TYPE,IS_GRANTABLE FROM information_schema.TABLE_PRIVILEGES ORDER BY 1,2,3,4",
        ]
    } else {
        [
            "SELECT rolname, '', rolcanlogin::text FROM pg_roles ORDER BY 1",
            "SELECT table_schema,table_name,table_type FROM information_schema.tables WHERE table_schema NOT IN ('information_schema','pg_catalog') ORDER BY 1,2",
            "SELECT grantee,table_schema,table_name,privilege_type,is_grantable FROM information_schema.table_privileges ORDER BY 1,2,3,4",
        ]
    };
    sql.into_iter().map(str::to_owned).collect()
}
impl Security {
    pub(super) fn accept(&mut self, mut frames: Vec<Grid>, e: Engine) {
        if frames.len() == 3 {
            let previous = self.selected.and_then(|i| self.users.rows.get(i));
            let object = self.target.and_then(|i| self.targets.rows.get(i));
            self.selected = previous.and_then(|old| {
                frames[0]
                    .rows
                    .iter()
                    .position(|row| row.get(..2) == old.get(..2))
            });
            self.target = object.and_then(|old| frames[1].rows.iter().position(|row| row == old));
            self.grants = frames.remove(2);
            self.targets = frames.remove(1);
            self.users = frames.remove(0);
            self.lookup = (0..self.targets.rows.len())
                .map(|i| {
                    (
                        (
                            self.targets.val(i, 0).to_owned(),
                            self.targets.val(i, 1).to_owned(),
                        ),
                        i,
                    )
                })
                .collect();
            if !self.loaded {
                self.section = 3;
            }
            self.loaded = true;
            if self.selected.is_none() && !self.users.rows.is_empty() {
                self.selected = Some(0);
            }
            self.index_grants(e);
            if let Some(o) = self.requested.take() {
                self.focus(o);
            }
            if self.target.is_none() {
                self.target = self
                    .assigned
                    .keys()
                    .flatten()
                    .next()
                    .copied()
                    .or_else(|| (!self.targets.rows.is_empty()).then_some(0));
            }
            self.reveal_target();
            self.roles = Grid::default();
            self.reset();
        } else if let Some(g) = frames.pop() {
            self.roles = g;
        }
    }
    pub(super) fn focus(&mut self, o: Object) {
        if !self.loaded {
            self.requested = Some(o);
            return;
        }
        let key = if o.kind == Kind::Database {
            (o.name, String::new())
        } else {
            (o.schema, o.name)
        };
        if let Some(&i) = self.lookup.get(&key) {
            self.section = 3;
            self.filter.clear();
            self.only_assigned = false;
            self.target = Some(i);
            self.reveal_target();
        }
    }
    fn reveal_target(&mut self) {
        if let Some(i) = self.target {
            if !self.targets.val(i, 1).is_empty() {
                self.expanded.insert(self.targets.val(i, 0).to_owned());
            }
            self.reveal = true;
        }
    }
    fn index_grants(&mut self, e: Engine) {
        self.summary_cache = None;
        self.assigned.clear();
        self.selected_grant = None;
        let user = self.grantee(e);
        for i in 0..self.grants.rows.len() {
            if self.grants.val(i, 0) != user {
                continue;
            }
            let schema = self.grants.val(i, 1);
            let name = self.grants.val(i, 2);
            let scope = if schema.is_empty() && name.is_empty() {
                None
            } else {
                let db = if e.mysql() && name.is_empty() {
                    schema.replace("\\_", "_").replace("\\%", "%")
                } else {
                    schema.into()
                };
                let Some(&id) = self.lookup.get(&(db, name.to_string())) else {
                    continue;
                };
                Some(id)
            };
            let perm = self.grants.val(i, 3);
            if perm != "USAGE" {
                self.assigned
                    .entry(scope)
                    .or_default()
                    .insert(perm.to_string(), self.grants.val(i, 4) == "YES");
            }
        }
    }
    pub(super) fn pending(&self) -> bool {
        !self.edits.is_empty()
    }
    fn reset(&mut self) {
        self.summary_cache = None;
        self.edits.clear();
    }
    fn set(&mut self, scope: Scope, key: &str, want: bool) {
        let has = self
            .assigned
            .get(&scope)
            .is_some_and(|a| a.contains_key(key));
        self.summary_cache = None;
        let d = self.edits.entry(scope).or_default();
        d.add.retain(|s| s != key);
        d.remove.retain(|s| s != key);
        if want != has {
            if want {
                d.add.push(key.into());
            } else {
                d.remove.push(key.into());
            }
        }
        if d.add.is_empty() {
            d.delegate = false;
            if d.remove.is_empty() {
                self.edits.remove(&scope);
            }
        }
    }
    fn grantee(&self, e: Engine) -> String {
        let Some(i) = self.selected else {
            return String::new();
        };
        if e.mysql() {
            format!("'{}'@'{}'", self.users.val(i, 0), self.users.val(i, 1))
        } else {
            self.users.val(i, 0).to_owned()
        }
    }
    fn account(&self, e: Engine) -> String {
        let Some(i) = self.selected else {
            return String::new();
        };
        let user = e.ident(self.users.val(i, 0));
        if e.mysql() {
            format!("{user}@{}", e.ident(self.users.val(i, 1)))
        } else {
            user
        }
    }
    fn scope(&self, e: Engine, scope: Scope) -> Option<(String, String, String)> {
        if scope.is_none() && e.mysql() {
            return Some((String::new(), String::new(), "*.*".into()));
        }
        let i = scope?;
        let schema = self.targets.val(i, 0);
        let name = self.targets.val(i, 1);
        if schema.is_empty() {
            return None;
        }
        let path = if name.is_empty() && e.mysql() {
            format!(
                "{}.*",
                e.ident(
                    &schema
                        .replace('\\', "\\\\")
                        .replace('_', "\\_")
                        .replace('%', "\\%")
                )
            )
        } else {
            e.table(schema, name)
        };
        Some((schema.into(), name.into(), path))
    }
    fn script(&self, e: Engine) -> String {
        let account = self.account(e);
        if account.is_empty() {
            return String::new();
        }
        let mut statements = vec![];
        for (&scope, change) in &self.edits {
            let Some((_, _, path)) = self.scope(e, scope) else {
                return String::new();
            };
            if !change.add.is_empty() {
                statements.push(format!(
                    "GRANT {} ON {path} TO {account}{};",
                    change.add.join(", "),
                    if change.delegate {
                        " WITH GRANT OPTION"
                    } else {
                        ""
                    }
                ));
            }
            if !change.remove.is_empty() {
                statements.push(format!(
                    "REVOKE {} ON {path} FROM {account};",
                    change.remove.join(", ")
                ));
            }
        }
        statements.join("\n")
    }
}

#[cfg(test)]
pub(in crate::remote::database) fn verify_grants(
    db: &mut driver::Db,
    p: &Profile,
    o: &Object,
) -> Result<()> {
    let mut s = Security {
        section: 3,
        ..Security::default()
    };
    let frames = queries(p.engine)
        .into_iter()
        .map(|q| db.one(&q))
        .collect::<Result<Vec<_>>>()?;
    s.accept(frames, p.engine);
    s.target = (0..s.targets.rows.len())
        .find(|i| s.targets.val(*i, 0) == o.schema && s.targets.val(*i, 1) == o.name);
    if p.engine == Engine::PostgreSQL {
        db.one("CREATE ROLE np_vis NOLOGIN")?;
        s.users.rows.push(vec![Some("np_vis".into())]);
    }
    s.selected = (0..s.users.rows.len()).find(|i| s.users.val(*i, 0) == "np_vis");
    assert!(s.selected.is_some() && s.target.is_some());
    for grant in [true, false] {
        s.reset();
        if grant {
            s.edits
                .entry(s.target)
                .or_default()
                .add
                .push("SELECT".into());
        } else {
            s.edits
                .entry(s.target)
                .or_default()
                .remove
                .push("SELECT".into());
        }
        db.one(&s.script(p.engine))?;
        if p.engine.mysql() {
            use mysql::prelude::Queryable as _;
            // A limited grantor may only see its own information_schema rows. Check as recipient.
            let opts = mysql::OptsBuilder::new()
                .ip_or_hostname(Some("127.0.0.1"))
                .tcp_port(p.port)
                .user(Some("np_vis"))
                .pass(Some(&p.password))
                .prefer_socket(false);
            let mut recipient = mysql::Conn::new(opts).map_err(driver::err)?;
            let can_read = recipient
                .query_drop(format!("SELECT 1 FROM {} LIMIT 1", o.path(p.engine)))
                .is_ok();
            assert_eq!(can_read, grant);
        } else {
            let check = format!(
                "SELECT has_table_privilege('np_vis',{},'SELECT')",
                sql::literal(p.engine, &o.path(p.engine))
            );
            assert_eq!(db.one(&check)?.val(0, 0), if grant { "t" } else { "f" });
        }
    }
    if p.engine == Engine::PostgreSQL {
        db.one("DROP ROLE np_vis")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_and_grant_option_are_explicit() {
        let mut s = Security {
            selected: Some(0),
            target: Some(0),
            section: 3,
            edits: BTreeMap::from([(
                Some(0),
                Delta {
                    delegate: true,
                    add: vec!["SELECT".into(), "INSERT".into()],
                    remove: vec!["UPDATE".into()],
                },
            )]),
            ..Security::default()
        };
        s.users.rows.push(vec![Some("u".into()), Some("%".into())]);
        s.targets
            .rows
            .push(vec![Some("şema".into()), Some("a.b".into())]);
        assert_eq!(
            s.script(Engine::MySQL),
            "GRANT SELECT, INSERT ON `şema`.`a.b` TO `u`@`%` WITH GRANT OPTION;\nREVOKE UPDATE ON `şema`.`a.b` FROM `u`@`%`;"
        );
        assert!(
            s.script(Engine::PostgreSQL)
                .contains("ON \"şema\".\"a.b\" TO \"u\"")
        );
        s.reset();
        assert!(!s.pending());
        assert!(s.script(Engine::MySQL).is_empty());
    }
}
