"""Validated, data-only schema descriptions for the disposable publisher."""
import json
import re

IDENT = re.compile(r"[a-z][a-z0-9_]{0,23}\Z")
LABEL = re.compile(r"[A-Za-z0-9][A-Za-z0-9 _.-]{0,47}\Z")
TYPES = {"text": "String", "u32": "u32", "u64": "u64", "bool": "bool"}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def identifier(value):
    check(isinstance(value, str) and IDENT.fullmatch(value),
          "Use lowercase identifiers (letters, digits and underscores, 24 characters max).")
    return value


def table_from(raw, source):
    check(isinstance(raw, dict), "Expected a table definition.")
    name = identifier(raw.get("name"))
    label = raw.get("label")
    check(isinstance(label, str) and LABEL.fullmatch(label), "Enter a short display name.")
    items = raw.get("fields")
    check(isinstance(items, list) and 3 <= len(items) <= 8, "Define between three and eight fields.")
    seen = set()
    roles = {}
    fields = []
    for field in items:
        check(isinstance(field, dict), "Invalid field definition.")
        key, kind, role = identifier(field.get("name")), field.get("type"), field.get("role")
        check(key not in seen and key not in {"id", "revision"}, "Duplicate or reserved field.")
        check(isinstance(kind, str) and kind in TYPES, "Unsupported field type.")
        check(role in ("title", "detail", "stock", ""), "Unsupported field role.")
        if role:
            check(role not in roles, "Assign each display role once.")
            check(kind in (("u32", "u64") if role == "stock" else ("text",)),
                  "Title and detail need text; stock needs u32 or u64.")
            roles[role] = key
        seen.add(key)
        fields.append({"name": key, "type": kind, "role": role})
    check(len(roles) == 3, "Assign title, detail, and stock fields.")
    return {"id": source, "name": name, "label": label, "fields": fields}


def rust_string(value):
    return json.dumps(value)  # Display labels are restricted to printable ASCII above.


def table_code(table):
    slug, source, label, fields = (table[key] for key in ("name", "id", "label", "fields"))
    name = f"studio_{slug}"
    row = "Studio" + "".join(part.capitalize() for part in slug.split("_")) + str(source)
    roles = {field["role"]: "field_" + field["name"] for field in fields if field["role"]}
    title, detail, stock = (roles[key] for key in ("title", "detail", "stock"))
    columns = "\n".join(
        ("        #[index(btree)]\n" if f["role"] == "title" else "")
        + f"        pub field_{f['name']}: {TYPES[f['type']]}," for f in fields
    )
    params = ", ".join(f"field_{f['name']}: {TYPES[f['type']]}" for f in fields)
    values = ", ".join("field_" + f["name"] for f in fields)
    text_checks = "\n".join(
        f'        if field_{f["name"]}.len() > 512 {{ return Err("Text field exceeds 512 bytes".into()); }}'
        for f in fields if f["type"] == "text"
    )
    extra = "".join(
        f'            detail.push_str(&format!(" · {f["name"]}: {{}}", row.field_{f["name"]}));\n'
        for f in fields if not f["role"]
    )
    detail_mut = "mut " if extra else ""
    return f'''mod t{source} {{
    use super::super::{{AnonymousViewContext, LabNativeRecord, ReducerContext, Source}};
    use spacetimedb::{{Table, table, reducer}};

    #[table(accessor = {name})]
    pub struct {row} {{
        #[primary_key]
        pub id: u16,
        pub revision: u64,
{columns}
    }}

    pub(super) const SOURCE: Source = Source {{
        id: {source}, label: {rust_string(label)}, action_id: 1, action_label: "Use one unit",
        read: project, write: use_one,
    }};

    fn project(ctx: &AnonymousViewContext, source: u16) -> Vec<LabNativeRecord> {{
        ctx.db.{name}().{title}().filter(""..).map(|row| {{
            let {detail_mut}detail = row.{detail};
{extra}            LabNativeRecord {{
                source, id: row.id, revision: row.revision, title: row.{title}, detail,
                status: if row.{stock} == 0 {{ "Out of stock" }} else {{ "Available" }}.into(),
                summary: format!("{{}} units available", row.{stock}), done: row.{stock} == 0,
            }}
        }}).collect()
    }}

    fn use_one(ctx: &ReducerContext, id: u16, expected: u64) -> Result<(), String> {{
        let key = ctx.db.{name}().id();
        let mut row = key.find(id).ok_or("Record no longer exists")?;
        if row.revision != expected {{ return Err("Record changed; review the current row".into()); }}
        row.{stock} = row.{stock}.checked_sub(1).ok_or("Out of stock")?;
        row.revision = row.revision.checked_add(1).ok_or("Record revision exhausted")?;
        key.update(row);
        Ok(())
    }}

    #[reducer]
    pub fn studio_add_{slug}(ctx: &ReducerContext, {params}) -> Result<(), String> {{
        crate::lab::require_admin(ctx)?;
{text_checks}
        if {title}.trim().is_empty() {{ return Err("Title is required".into()); }}
        let table = ctx.db.{name}();
        if table.count() >= 100 {{ return Err("Disposable table is limited to 100 rows".into()); }}
        let id = table.iter().map(|row| row.id).max().unwrap_or(0)
            .checked_add(1).ok_or("Record IDs exhausted")?;
        table.try_insert({row} {{ id, revision: 1, {values} }})
            .map_err(|error| error.to_string())?;
        Ok(())
    }}
}}
''', row


def module(tables, migration=""):
    sources = ", ".join(f"t{table['id']}::SOURCE" for table in tables)
    return (
        "\n".join(table_code(table)[0] for table in tables)
        + f"pub(super) const SOURCES: &[super::Source] = &[{sources}];\n"
        + migration
    )


def migration_code(generated, table, widened):
    name, source = "studio_" + table["name"], table["id"]
    _, row = table_code(table)
    # Refuse unexpected dropped tables, even if the scaffolder generated types
    # for them. This publisher only accepts one reviewed widening per update.
    check(re.findall(r"accessor = ([a-z0-9_]+)", generated) == [name],
          "The migration would drop something other than the reviewed table.")
    scaffold = "mod migrate;"
    check(generated.count(scaffold) == 1, "Unexpected 2.19 migration scaffold.")
    copied = "\n".join(
        f"                field_{f['name']}: "
        + (f"u64::from(row.field_{f['name']})," if f["name"] == widened else f"row.field_{f['name']},")
        for f in table["fields"]
    )
    return "\nmod reviewed_migration {\n" + generated.replace(scaffold, f'''
mod migrate {{
    use super::Dropped;
    use super::super::t{source}::{{{row}, {name}}};
    use spacetimedb::{{MigrationContext, Table}};
    pub(super) fn migrate(ctx: &MigrationContext<Dropped>) -> Result<(), String> {{
        let old = ctx.dropped.{name}();
        let new = ctx.db.{name}();
        for row in old.iter() {{
            new.try_insert({row} {{
                id: row.id,
                revision: row.revision,
{copied}
            }}).map_err(|error| error.to_string())?;
        }}
        if old.count() != new.count() {{
            return Err("Row count changed; aborting migration".into());
        }}
        Ok(())
    }}
}}
''') + "\n}\n"
