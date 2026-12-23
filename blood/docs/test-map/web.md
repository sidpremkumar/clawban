# HTTP and sockets

The 16 tests of `rust/crates/clawban-integrations/src/http` and the one of its `lib.rs`. The downloads of icons and of pictures
in pull requests are tested there too: `github/` has no test of a guarded download, only of pictures it uploads with `gh`.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/lib.rs` `one_tls_crypto_provider_is_linked` | not covered: Blood links no crypto of its own; Apple's networking does TLS |
| `clawban-integrations/src/http/status.rs` `the_summary_names_what_is_wrong_else_counts` | later: step 6: how services are doing is worked out by the engine, for `Read.Health`; `web` knows no services |
| `clawban-integrations/src/http/ureq_client.rs` `a_post_carries_its_headers_and_length` | later: step 5: plain calls |
| `clawban-integrations/src/http/ureq_client.rs` `a_redirect_is_handed_back_unless_asked_for` | later: step 5: plain calls |
| `clawban-integrations/src/http/ureq_client.rs` `size_and_time_are_capped` | later: step 5: plain calls |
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
