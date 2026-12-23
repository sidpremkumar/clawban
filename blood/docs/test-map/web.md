# HTTP and sockets

The 16 tests of `rust/crates/clawban-integrations/src/http` and the one of its `lib.rs`. The downloads of icons and of pictures
in pull requests are tested there too: `github/` has no test of a guarded download, only of pictures it uploads with `gh`.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/lib.rs` `one_tls_crypto_provider_is_linked` | not covered: Blood links no crypto of its own; Apple's networking does TLS |
| `clawban-integrations/src/http/status.rs` `the_summary_names_what_is_wrong_else_counts` | later: step 6: how services are doing is worked out by the engine, for `Read.Health`; `web` knows no services |
| `clawban-integrations/src/http/ureq_client.rs` `a_post_carries_its_headers_and_length` | `scripts/web/ask_tests.blood` "a post carries its headers and its body, and nothing about the user" |
| `clawban-integrations/src/http/ureq_client.rs` `a_redirect_is_handed_back_unless_asked_for` | `scripts/web/ask_tests.blood` "redirects are answers, or are followed over https without anything the caller sent" |
| `clawban-integrations/src/http/ureq_client.rs` `size_and_time_are_capped` | `scripts/web/ask_tests.blood` "requests, their limits and what goes wrong", "the time limit is for all of it, and a cancelled task ends its request (timed)" |
| `clawban-integrations/src/http/images.rs` `a_picture_is_known_by_its_first_bytes` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/images.rs` `neither_download_reaches_this_machine` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `every_reserved_range_is_refused` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `only_plain_https_addresses_are_requested` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `a_private_address_in_the_url_is_refused_without_a_lookup` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `a_host_with_any_private_address_is_refused_before_connecting` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `the_connection_goes_to_the_address_that_was_checked_under_the_original_name` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `a_certificate_for_another_name_is_refused` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `a_certificate_nobody_vouches_for_is_refused` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `redirects_bad_lengths_and_oversized_bodies_are_refused` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `a_page_is_not_a_picture` | later: step 5: guarded downloads |
| `clawban-integrations/src/http/guarded_tests.rs` `every_redirect_is_checked_like_the_first_address` | later: step 5: guarded downloads |

Different from the Rust app, and meant to be:

- An address with a user name or password in it is refused, also the Grafana address the user typed, which Rust takes. The
  message doesn't show it.
- A redirect that is followed takes none of the caller's headers along, on the same host either. Rust's client keeps all but
  `Authorization`, but nothing in the Rust app follows redirects with it.

New here: certificates, cancelling, plain http and its look-alikes, and that nothing is left over, in `scripts/web/ask_tests.blood`.
