package workflows

import "cue.dev/x/githubactions"

let checkout = {uses: "actions/checkout@v7"}
let rustCache = {uses: "Swatinem/rust-cache@v2"}

githubactions.#Workflow & {
	name: "pipeline"
	on: {
		push: {
			branches: ["main"]
			tags:     ["v*"]
		}
		pull_request:      {}
		workflow_dispatch: {}
	}
	jobs: {
		action: {
			"runs-on": "ubuntu-latest"
			steps: [
				checkout,
				{
					uses: "./"
					with: dir: "example"
				},
			]
		}

		check: {
			"runs-on": "ubuntu-latest"
			steps: [
				checkout,
				{
					uses: "jdx/mise-action@v4"
					with: {
						install:      true
						cache:        true
						experimental: true
					}
				},
				{
					uses: "actions-rust-lang/setup-rust-toolchain@v1"
					with: cache: false
				},
				rustCache,
				{
					name: "build"
					run:  "cargo test --no-run"
				},
				{
					name: "formatting"
					run:  "cargo fmt --all -- --check"
				},
				{
					name: "check"
					run:  "cargo check"
				},
				{
					name: "clippy"
					run:  "cargo clippy -- -D warnings"
				},
				{
					name: "test"
					run:  "cargo nextest run"
				},
				{
					name: "builds docs"
					run:  "cargo run -- build example"
				},
				{
					name: "Check workflows are up to date"
					uses: "sondr3/execuetion@v0.2.1"
					env: GITHUB_TOKEN: "${{ github.token }}"
				},
			]
		}

		cargo_publish: {
			if:          "startsWith(github.ref, 'refs/tags/v')"
			needs:       "check"
			name:        "Publish Cargo Package"
			"runs-on":   "ubuntu-latest"
			environment: "release"
			permissions: "id-token": "write"
			steps: [
				checkout,
				{
					uses: "actions-rust-lang/setup-rust-toolchain@v1"
					with: cache: false
				},
				rustCache,
				{
					uses: "rust-lang/crates-io-auth-action@v1"
					id:   "auth"
				},
				{
					run: "cargo publish"
					env: CARGO_REGISTRY_TOKEN: "${{ steps.auth.outputs.token }}"
				},
			]
		}

		github_build: {
			if:    "startsWith(github.ref, 'refs/tags/v')"
			needs: "check"
			name:  "Build release binaries"
			strategy: {
				"fail-fast": false
				matrix: {
					target: [
						"x86_64-unknown-linux-gnu",
						"x86_64-unknown-linux-musl",
						"x86_64-apple-darwin",
						"aarch64-apple-darwin",
					]
					include: [
						{
							target: "x86_64-unknown-linux-gnu"
							os:     "ubuntu-latest"
							name:   "statisk-x86_64-unknown-linux-gnu.tar.gz"
						},
						{
							target: "x86_64-unknown-linux-musl"
							os:     "ubuntu-latest"
							name:   "statisk-x86_64-unknown-linux-musl.tar.gz"
						},
						{
							target: "x86_64-apple-darwin"
							os:     "macos-latest"
							name:   "statisk-x86_64-apple-darwin.tar.gz"
						},
						{
							target: "aarch64-apple-darwin"
							os:     "macos-14"
							name:   "statisk-aarch64-apple-darwin.tar.gz"
						},
					]
				}
			}
			"runs-on": "${{ matrix.os }}"
			steps: [
				checkout,
				{
					uses: "actions-rust-lang/setup-rust-toolchain@v1"
					with: {
						target: "${{ matrix.target }}"
						cache:  false
					}
				},
				rustCache,
				{
					name: "Install musl tools"
					if:   "matrix.target == 'x86_64-unknown-linux-musl'"
					run:  "sudo apt-get install -y musl-tools libssl-dev"
				},
				{
					name: "Build target"
					run:  "cargo build --release --target ${{ matrix.target }}"
				},
				{
					name: "Prepare build artifacts [-nix]"
					run: """
						cd target/${{ matrix.target }}/release
						strip statisk
						cp ../assets/* .
						tar czvf ../../../${{ matrix.name }} statisk _statisk statisk.1 statisk.bash statisk.elv statisk.fish _statisk.ps1
						cd -
						"""
				},
				{
					name: "Upload build artifact"
					uses: "actions/upload-artifact@v7"
					with: {
						name: "${{ matrix.name }}"
						path: "${{ matrix.name }}"
					}
				},
			]
		}

		github_release: {
			if:        "startsWith(github.ref, 'refs/tags/v')"
			name:      "Create GitHub Release"
			needs:     "github_build"
			"runs-on": "ubuntu-latest"
			permissions: contents: "write"
			steps: [
				checkout,
				for artifact in [
					"statisk-x86_64-unknown-linux-gnu.tar.gz",
					"statisk-x86_64-unknown-linux-musl.tar.gz",
					"statisk-x86_64-apple-darwin.tar.gz",
					"statisk-aarch64-apple-darwin.tar.gz",
				] {
					name: "Download \(artifact)"
					uses: "actions/download-artifact@v8"
					with: {
						name: artifact
						path: "."
					}
				},
				{
					name: "Create GitHub release"
					uses: "softprops/action-gh-release@v3"
					with: {
						body_path: "CHANGELOG.md"
						files: """
							statisk-x86_64-apple-darwin.tar.gz
							statisk-aarch64-apple-darwin.tar.gz
							statisk-x86_64-unknown-linux-gnu.tar.gz
							statisk-x86_64-unknown-linux-musl.tar.gz
							"""
					}
					env: GITHUB_TOKEN: "${{ secrets.GITHUB_TOKEN }}"
				},
			]
		}
	}
}
