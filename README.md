# Project notice · Spitzli Cloud plugin

A working [Spitzli Cloud](https://github.com/spitzli/cloud) plugin and the
starting point for your own. It contains one unary project read, its
Protobuf source, a pinned manifest and descriptor, typed non-secret settings,
both UI contributions, a Rust provider with tests, and the `cloud-plugin`
CLI that creates new plugins from it.

The example `Project notice` plugin answers a read for a project with an
operator-configured notice, a severity and, if enabled, the project ID.

## Start your plugin

**From GitHub:** select **Use this template** → **Create a new repository**
on [cloud-plugin/template](https://github.com/cloud-plugin/template),
or run:

```sh
gh repo create my-org/my-plugin --template cloud-plugin/template --public --clone
```

Then give the copy its own name and namespace with the CLI (next section),
or edit the files by hand and run `cargo run -p cloud-plugin -- descriptor`.

**With the CLI:** create a separate, independently buildable plugin:

```sh
cargo run --locked -p cloud-plugin -- new ../invoice-status \
  --name "Invoice status" --namespace acme.invoices.v1 --version 0.1.0
cd ../invoice-status
cargo test --locked
```

`new` checks the name, namespace and version against the rules Spitzli Cloud
enforces, refuses non-empty destinations and never overwrites a file. It
writes the Protobuf source, manifest and bindings, the provider, its tests,
CI and this README, and then generates and pins the descriptor. The CLI
embeds its source files, so `cargo install --locked --path cli` works too.

| Input | Becomes |
|---|---|
| `--namespace acme.invoices.v1` | Protobuf package, `proto/acme/invoices/v1/`, binding prefix |
| `--name "Invoice status"` | UI title, `invoice_status` binding suffix, `invoice-status-provider` crate |
| `--version 0.1.0` | `version` in `manifest.yml` (increase it for each approved upgrade) |

## Layout

| Path | Purpose |
|---|---|
| `proto/example/projectnotice/v1/project_notice.proto` | The plugin contract: one service, one unary `Read`, its messages and `Configuration` |
| `buf.yaml` and `buf.lock` | Pinned public Core contract for `ProjectId` (see `NOTICE`) |
| `manifest.yml` | Bindings, permission, configuration message, UI contributions and the descriptor SHA-256 |
| `descriptor.bin` | Generated `FileDescriptorSet` of the plugin file without imports |
| `provider/` | gRPC provider. `build.rs` generates the bindings from the `.proto` in `manifest.yml`'s namespace |
| `cli/` | `cloud-plugin new` and `cloud-plugin descriptor` |

## What Spitzli Cloud supports

- **One read per plugin.** One service with one unary RPC. Its input has a
  single `spitzli.cloud.v1.ProjectId project` field. Core fills it after
  authorizing the caller. Messages stay in your namespace and use typed
  fields (no `bytes`).
- **Bindings.** Core exposes the read over REST, public gRPC, WebSocket and
  MCP under the names in `manifest.yml`. Callers need an explicit project grant
  for the declared `permission`.
- **Typed settings.** `configuration` names a message in your package. Staff
  edit it per provider instance in the operator panel. Core validates it
  against the pinned descriptor and sends it with each call in the binary
  `spitzli-extension-config-bin` gRPC metadata. Use it only for non-secret
  values. Provider credentials stay in your deployment.
- **Declarative UI.** `installation_settings` renders a form from the
  configuration schema in the operator panel (`/plugins/{instance}`).
  `project_tools` lists the read in the customer Console
  (`/projects/{project}/tools`) for users whose grant Core confirms. Spitzli
  Cloud does not run plugin JavaScript or plugin pages. Isolated plugin pages
  need a future microfrontend contract.
- **Private plugins.** Add `private: true` to the manifest to hide all
  bindings from callers without a grant.

After changing the `.proto` or the namespace, regenerate and pin:

```sh
cargo run --locked -p cloud-plugin -- descriptor          # write descriptor.bin and the SHA-256
cargo run --locked -p cloud-plugin -- descriptor --check  # CI: fail if either is stale
```

## Build and run the provider

```sh
cargo test --locked
cargo build --locked --release
PROVIDER_LISTEN=127.0.0.1:50061 PROVIDER_TOKEN="$(openssl rand -hex 32)" \
  target/release/project-notice-provider
```

The provider listens on loopback only and accepts calls carrying
`authorization: Bearer $PROVIDER_TOKEN`. It logs one structured line per
read with Core's `x-request-id`, so Core's audit and the provider logs
correlate.

## Validate and call it with Spitzli Cloud

Use the same revision as the validator in `.github/workflows/ci.yml`.

```sh
git clone --branch main https://github.com/spitzli/cloud.git ../cloud
cd ../cloud
bun tools/plugin-sources.ts
bun install --frozen-lockfile
cargo build --locked -p server
target/debug/server validate-extension ../my-plugin/manifest.yml ../my-plugin/descriptor.bin
target/debug/server describe-extension ../my-plugin/manifest.yml ../my-plugin/descriptor.bin
just test-plugin ../my-plugin ../my-plugin/target/debug/project-notice-provider
```

`just test-plugin` needs Docker. It starts disposable PostgreSQL state and
installs, approves and grants the plugin. It calls the read as an allowed and
a denied user and from another workspace, sets the first string setting
through the operator API and checks that the provider receives it.

To install it in a Spitzli Cloud deployment, give Core the files and the
provider credential, then approve, enable and grant:

```yaml
extension:
  manifest: /etc/spitzli/plugins/project-notice/manifest.yml
  descriptors: /etc/spitzli/plugins/project-notice/descriptor.bin
  provider_endpoint: http://127.0.0.1:50061
  provider_token_file: /run/secrets/project-notice-provider.token
```

```sh
server --config cloud.yml extension install
server --config cloud.yml extension enable-provider
server --config cloud.yml extension grant PROJECT_ID SUBJECT
```

## License

Apache-2.0. See `LICENSE` and `NOTICE`.


## Core Protobuf dependency

This plugin pins the public `buf.build/spitzli/cloud` schema with `buf.yaml`
and `buf.lock`. The plugin descriptor contains only the plugin contract.
The [Buf CLI](https://buf.build/docs/cli/installation/) resolves the locked
schemas for Rust code generation and descriptor checks during development.

## Releasing a plugin

Use Conventional Commits. Run **Semantic plugin release** from Actions on
`main` to preview the semantic version and changelog. Synchronize the package,
lockfile and manifest versions in a reviewed change. Dispatch again on
`main` with **publish** enabled and the approved version, such as `0.1.0`.
A pushed tag never starts a release. The GitHub source release includes a
generated changelog. Registering a runtime artifact is a separate step.
