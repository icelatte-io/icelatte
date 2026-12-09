"""DEC-52 mutants: channel binding is negotiated by the offer.

B — the client's offer, policy and plain attempt (`icelatte_client::client`);
S — the server's named refusal and the variant it names
    (`icelatte::serve`, `icelatte_wire::auth`, `icelatte_wire::scram`).

Not mutated: the limit of one plain attempt after a refusal — no IcelatteDB
host refuses a bound exchange under TLS, so no wire drives the path.
"""

W11 = ["cargo", "test", "-p", "icelatte", "--test", "wpt11_client"]
LIB = ["cargo", "test", "-p", "icelatte-client", "--lib"]
TLS = ["cargo", "test", "-p", "icelatte", "--test", "tls"]

CL = "crates/icelatte-client/src/client.rs"
SV = "crates/icelatte/src/serve.rs"
AU = "crates/icelatte-wire/src/auth.rs"
SC = "crates/icelatte-wire/src/scram.rs"

MUTANTS = [
    ("B01", CL, "    binding != Some(Binding::Require) && verified", "    binding != Some(Binding::Require)", LIB),
    ("B02", CL, "    let mut offer = tls_on(connection) && binding != Some(Binding::Disable);", "    let mut offer = tls_on(connection);", W11),
    ("B03", CL, "    let mut offer = tls_on(connection) && binding != Some(Binding::Disable);", "    let mut offer = false;", W11),
    ("B04", CL, '                && hint.contains("SCRAM-SHA-256-PLUS")', "                && true", LIB),
    ("S01", SV, "                        if matches!(e, icelatte_wire::auth::AuthError::ChannelBinding) {", "                        if false && matches!(e, icelatte_wire::auth::AuthError::ChannelBinding) {", TLS),
    ("S02", AU, "                        method: if server.is_channel_bound() {", "                        method: if false && server.is_channel_bound() {", W11),
    ("S03", SC, '        self.gs2_header.starts_with("p=")', '        self.gs2_header.starts_with("x=")', W11),
    ("S04", SV, "                let method_run = if server.is_channel_bound() {", "                let method_run = if false && server.is_channel_bound() {", W11),
]
