---
name: first-deploy
description: Deploy an Espalier Databricks project for the first time. Covers signing in, workspace, catalog and schema, SQL warehouse, Azure or AWS machine types, and serving endpoints that need a model first. Use when a project with a databricks.yml has never been deployed, or when its first deploy or run fails.
---

# First deploy to Databricks

A new project has placeholders that only the user can fill in. Settle them first, in this order,
because each step needs the one before. Look things up rather than asking where you can, and ask
the rest in one go.

If Databricks' own skills are installed (`databricks-dabs`, `databricks-jobs` and others), use them
for questions about Databricks itself. This one covers only what a new project needs.

## 1. Workspace and sign-in

1. `databricks auth profiles` lists the saved sign-ins. If there are several, ask which to use.
2. If there are none, ask for the workspace address. The user has to run this, since it opens a
   browser: `databricks auth login --host <address>`.
3. Check it with `databricks current-user me`. Add `--profile <name>` here and below unless it's
   the default.
4. Look at `workspace.host` for each target in `databricks.yml`. Replace any placeholder, such as
   one with a long run of zeros.

## 2. Catalog and schema

The bundle doesn't create these, and code that uses a missing one fails when it runs.

1. Read the `dev` values of `catalog` and `schema` in `databricks.yml`.
2. `databricks catalogs list` shows what the user can see. If the catalog isn't there, ask which to
   use and change the `dev` target.
3. `databricks schemas get <catalog>.<schema>`. If it's missing, ask, then create it with
   `databricks schemas create <schema> <catalog>`.

## 3. Compute

- **Machine type.** If a file in the project sets `node_type_id`, it must match the cloud. `i3.xlarge`
  is AWS only. For an address ending in `azuredatabricks.net`, use `Standard_DS3_v2`.
  `databricks clusters list-node-types` lists every choice.
- **SQL warehouse.** If `databricks.yml` has a `warehouse_id` variable with no default, show the user
  `databricks warehouses list` and set the one they pick.

## 4. Things that must exist already

- **Serving endpoint.** It needs a registered version of the model, so it can't be in the very first
  deploy. Follow "First deploy" in `AGENTS.md`.
- **Tables** used by a dashboard or a Genie Agent, and the files a pipeline reads. Check that each
  exists: `databricks tables get <catalog>.<schema>.<table>`.

## 5. Deploy

1. Run the tests, then `databricks bundle validate`.
2. `databricks bundle plan` lists what will be created. Show the user, with the workspace and
   target, and ask before going on.
3. `databricks bundle deploy`.
4. `databricks bundle summary` shows the links. Run the job, pipeline or app with
   `databricks bundle run <key>`, and check its result.

In a `mode: development` target, names get a `[dev <user>]` prefix and schedules are paused. That's
expected.

## If it fails

| Error | Likely cause |
|---|---|
| Can't resolve the host, or no default credentials | Step 1 |
| `CATALOG` or `SCHEMA` not found | Step 2 |
| Node type not supported | Step 3 |
| No value for a required variable | Step 3, the SQL warehouse |
| The registered model or its version doesn't exist | Step 4, the serving endpoint |
| Permission denied | Tell the user exactly what access is missing. Only an admin or owner can give it |

## Finish

Tell the user what is running and where, with links. List the settings you changed in
`databricks.yml`, and what staging and prod still need. Don't deploy to those.
