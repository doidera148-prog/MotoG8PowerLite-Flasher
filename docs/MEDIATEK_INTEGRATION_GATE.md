# MediaTek integration approval gate — XT2055-2

## Purpose and current decision

This document defines the evidence required before this application may move from passive USB observation to any active MediaTek transport integration.

**Current decision: NOT APPROVED.** The application may enumerate USB descriptors only. It must not perform a BROM handshake, upload a Download Agent (DA), negotiate authentication, read device memory, or write/erase/format partitions.

The maintainer's device-specific requirement is that XT2055-2 firmware recovery uses the official MediaTek BROM path, not ordinary Fastboot. Fastboot remains limited to read-only identity diagnostics. Motorola's public RSD/LMST troubleshooting material documents BROM and Preloader failure modes, but does not publish a complete XT2055-2 protocol contract. Evidence that an official tool has BROM support is not an integration specification for this model.

## Firmware manifest cross-reference boundary

When a ZIP contains a unique recognized `flashfile.xml`, the application exposes its bounded metadata inventory alongside the Scatter inventory. Each recognized XML file reference is matched against non-directory ZIP entries using exact archive-name equality.

- The report exposes the XML root, element count, declared operation labels, partition labels, and per-reference file availability.
- An XML operation label such as `flash` or `erase` is descriptive untrusted metadata only. It is never converted into a host command or device operation.
- A present file reference proves only that an entry with the exact name exists in the ZIP central directory; it does not prove payload integrity, signature validity, correct partition mapping, device compatibility, or authorization.
- Missing references are reported as package inconsistencies. Shared references and repeated declarations remain inventory observations, not automatic permission to write.
- ZIP CRC verification remains a separate explicit pass. CRC-32 detects accidental corruption; it is not cryptographic authenticity.

## Static artifact inspector boundary

The local artifact inspector is an offline triage aid only. It computes a bounded streaming SHA-256, records a short header, and searches for known text markers. Its output is not a Download Agent parser or validator.

- `sha256` covers the complete inspected file and identifies its bytes; it does not establish who supplied the file, whether it is vendor-signed, or whether it is authorized.
- `digest_scope` is `entire_file`; this is an integrity identifier, not a provenance or authenticity verdict.
- `provenance_status` remains `not_established` until an independently verifiable source chain is available.
- `detected_format` identifies only a recognizable file header; it does not validate the complete container.
- `platform_markers` are byte-string matches and may occur in unrelated data.
- `structural_validation` is always `not_performed` in this implementation.
- HWCODE verification, exact XT2055-2 compatibility, service authorization, and artifact execution remain false.
- A filename extension, marker, digest, or apparent executable format must never promote an artifact to an approved DA.

## Evidence classes

| Evidence | What it can establish | What it cannot establish |
| --- | --- | --- |
| USB VID/PID and interface descriptors | A USB device was enumerated and a provisional stage label may apply | Exact handset identity, protocol readiness, authorization, DA compatibility |
| ADB properties | OS-reported model/build observations while Android is running | Cryptographic identity or powered-off recovery eligibility |
| Fastboot product/lock observations | Limited bootloader identity/state observations | XT2055-2 low-level recovery path or permission to write |
| Scatter and ZIP inventory | Package-declared platform, partition names, and file references | Vendor provenance, signature validity, partition safety, DA/auth authorization |
| Community repair reports | Leads for further verification | Official authorization or a reproducible vendor contract |
| Official public documentation | Explicitly documented supported behavior and constraints | Undocumented APIs, private service internals, or unstated model support |
| Written vendor/service authorization | Only the specific scope and terms it explicitly grants | Any broader model, package, region, operation, or credential use |

No combination of weak observations may be promoted into an authorization decision.

## Mandatory gates before active transport work

Every gate below must be satisfied with a reviewable artifact. An empty, ambiguous, community-only, or unverifiable answer is a fail-closed stop.

### G1 — Exact target and service eligibility
- [ ] Exact model SKU XT2055-2 and hardware variant are named by an authoritative source or authorized service workflow.
- [ ] Exact SoC/platform MT6765 and supported storage configuration are documented for that service recipe.
- [ ] Supported region, sales channel, carrier, HW Code, and firmware/build constraints are explicit where applicable.
- [ ] The authorized workflow explicitly covers this model and recovery scenario, not merely another MTK handset or generic Motorola tooling.

### G2 — Authorized integration boundary
- [ ] A public vendor SDK/API or written authorization permits this independent application to invoke the relevant service operation.
- [ ] Permitted host operating systems, driver model, redistribution terms, and dependencies are documented.
- [ ] The contract explicitly permits the proposed automation; a user-facing GUI workflow or private endpoint is not an API contract.
- [ ] No private LMST/RSD protocol, undocumented endpoint, credential extraction, token replay, or authentication bypass is required.

### G3 — Download Agent provenance and compatibility
- [ ] The DA is supplied or explicitly approved by Motorola/authorized service for the exact XT2055-2 variant and firmware/service channel.
- [ ] Its source, version, cryptographic digest, signature-validation method, and redistribution/use rights are documented.
- [ ] Compatibility rules for DA versus SoC revision, storage, security state, and firmware package are explicit.
- [ ] The DA is never inferred, fabricated, extracted from unrelated tools, or selected solely from a Scatter filename/platform string.

### G4 — Authentication and security gates
- [ ] Required SLA/DAA/SBC and other security checks are documented by the authorized contract.
- [ ] Authentication is performed only through the vendor-authorized mechanism and credentials remain protected.
- [ ] The implementation does not bypass, emulate, disable, downgrade, or weaken any security check.
- [ ] Failure, expiry, revocation, and device rejection behavior are specified and fail closed.

### G5 — Transport and session lifecycle
- [ ] Officially supported USB VID/PID/interface expectations are documented for this exact model and stage, including known variations.
- [ ] BROM and Preloader are modeled as distinct stages; passive enumeration is not treated as a live protocol session.
- [ ] Interface ownership, driver binding, timeouts, cancellation, disconnect/reconnect, and exclusive-access behavior are specified.
- [ ] No protocol bytes or command sequence are implemented from forum posts, generic MTK libraries, or guessed packet formats.
- [ ] Session establishment is separately approved and tested before any DA transfer is considered.

### G6 — Firmware/package acceptance
- [ ] Package provenance and signature verification are defined by an authoritative Motorola contract.
- [ ] Exact build, region/channel, device variant, partition map, slot behavior, and downgrade/anti-rollback rules are validated.
- [ ] The relationship between Scatter metadata, service recipe, and actual write set is explicit.
- [ ] Special/protected partitions and user-data consequences are documented; no write set is inferred from is_download, offsets, filenames, or signature_frp.

### G7 — Failure safety and recovery
- [ ] Vendor-documented behavior exists for interruption, USB loss, power loss, DA rejection, auth failure, and partial operation.
- [ ] Recovery from each failure is defined without relying on undocumented commands or bypasses.
- [ ] User-data loss, device-brick risk, and required power/cable/host conditions are disclosed.
- [ ] A supported non-destructive validation path and test strategy exist before any destructive path is considered.

### G8 — Engineering and release controls
- [ ] Protocol/state machine is reviewed independently and has deterministic unit tests using mocks/fixtures only.
- [ ] Hardware-in-the-loop tests are performed only on explicitly authorized sacrificial/test devices under the vendor procedure.
- [ ] Logs redact serials, IMEI, credentials, tokens, signed URLs, and sensitive service responses.
- [ ] The UI distinguishes observation, eligibility, authorization, session readiness, and operation completion as separate states.
- [ ] Destructive operations require a separate explicit design review and user authorization; this checklist alone never enables them.

## Allowed work while approval is pending
- Passive USB enumeration of VID/PID and descriptors without opening the device.
- Bounded manual snapshots and aggregate, in-memory history.
- Read-only ADB identity and limited Fastboot diagnostics.
- ZIP/Scatter/Sparse inventory, hashing, and structural validation.
- Documentation, test fixtures, UI clarity, and state modeling that does not imply a live connection.

## Explicitly out of scope
- BROM sync/handshake, DA upload, memory read/write, partition operations, erase, format, or reboot-to-service commands.
- SLA/DAA/SBC bypass, forged DA/auth material, credential/token extraction, replay, or private service endpoint automation.
- Treating VID/PID, Scatter metadata, a matching build string, or a community repair report as authorization.
- Sending signature_frp or any other package artifact to the device without an authoritative documented contract.
- Replacing the official Motorola service workflow with generic SP Flash Tool behavior.

## Decision record

| Item | Current status |
| --- | --- |
| Device-specific BROM recovery requirement | Maintainer-confirmed project constraint |
| Motorola public evidence of BROM/Preloader service diagnostics | Available; not a per-model protocol specification |
| XT2055-2-specific official transport recipe | Not established in public documentation reviewed |
| Authorized third-party integration contract | Not established |
| Approved XT2055-2 DA provenance and digest | Not established |
| Authentication contract for this application | Not established |
| Active MediaTek session implementation | Not implemented |
| Device write operations | Disabled |

**Decision remains NOT APPROVED** until all mandatory gates have explicit supporting evidence and a separate engineering review records the approval scope. Passing this checklist for one operation or firmware build must not be generalized to other variants or builds.


## Local evidence report semantics

The GUI's evidence report is intentionally a static snapshot of repository-known facts, not a live verifier. **Partial** means limited evidence exists but does not satisfy the gate; **Pending** means required evidence has not been established; **Blocked** means an authorization prerequisite is absent. No status is equivalent to approval. The report must remain fail-closed until a separate review records authoritative evidence and the exact permitted scope.


## Export format

The GUI export uses the schema identifier `motog8powerlite-flasher/mediatek-integration-evidence`, version 1. It records a UTC generation timestamp, target project/model metadata, the global `NOT_APPROVED` decision, and the eight static gate records with their current status and limitations. Privacy declarations explicitly state that serial, IMEI, credentials/tokens, local paths, and firmware payloads are excluded. The JSON is a documentary snapshot only; it must never be consumed as a machine authorization token or as permission to start an active transport session.


### Automated export contract tests

The JSON export contract is tested with Node's built-in `node:test` runner (`npm test`). Tests pin the schema/version and XT2055-2 target, require exactly eight documented gates, constrain gate statuses, assert that active transport and device writes remain disabled, and verify the explicit privacy-exclusion declarations. These tests validate the local report structure only; they do not validate Motorola authorization or firmware authenticity.


## New device-specific community evidence — 2022/2024

Two public repair logs for the exact XT2055-2 / `blackjack_64` family add useful implementation evidence, but remain community reports rather than Motorola authorization:

- A 2022 MT6765 / HWCODE 0x0766 report identifies USB 0E8D:0003, reads a `blackjack_64` preloader, names a generic `MTK_AllInOne_DA.bin`, reports successful DA synchronization, identifies eMMC, and reads the partition table.
- A September 2024 report identifies the same model/platform and reports successful DA initialization and eMMC/partition discovery using a commercial service tool. Its log describes a different security configuration and an authentication-bypass claim; that claim is explicitly **not** treated as an implementation recipe or authorization evidence.

The reports do not establish that either DA is Motorola-approved, that the artifacts are redistributable, or that the Software Fix/RSA uses the same DA. The different reported security flags also show why the application must not hardcode a single SLA/DAA state from a forum log. Security state and handshake behavior must be established by an authorized, device-specific contract.

References:
- GSM-Forum XT2055-2 / MT6765 DA initialization report: https://forum.gsmhosting.com/vbb/f970/post-here-all-successfully-repaired-phones-ultimate-multi-tool-3307413/index512.html
- HostingUnlock XT2055-2 service-tool report: https://hostingunlock.com/threads/frp-moto-g8-power-lite-xt2055-2-cuenta-google-nueva-seguridad-unlockto.73729/

Engineering consequence:
- We now have community evidence that a DA can be initialized and eMMC/partition metadata read on this target family.
- This is sufficient to refine the research checklist and test fixtures, **not** to implement an active transport or select a DA.
- Keep DA provenance, authentication authorization, and exact Motorola Software Fix compatibility as separate unresolved gates.

### USB descriptor export semantics

The version 1 JSON export includes a `usb_observation_semantics` object. Its `DESCRIPTOR_ONLY` scope explicitly records that USB enumeration does not verify the handset model, start a protocol session, establish Motorola service authorization, or permit active transport. VID/PID and interface descriptors are bus observations only. These fields are fixed negative assertions about the implementation's current scope, not claims about the connected device's actual service state. Automated Node tests pin this object and its fail-closed values.


## Atualização de evidência — DA público para a família XT2055

O arquivo `MT6765_moto_xt2055.bin`, publicado em `lazaro-jesus/mtk-assets`, foi fornecido ao projeto e inspecionado offline. O SHA-256 observado é `ff49d868352ca50652f45283ce2e0943ea51adfd98873c3d9da32bb5d4244c68`. O container apresenta HWCODE DADA `0x6765`, subcode `0x8A00` e três seções estruturalmente dentro dos limites do arquivo.

Essa evidência melhora o inventário de candidatos, mas **não satisfaz G1, G2, G3 ou G4**: a referência é para XT2055 em geral, não uma aprovação explícita para XT2055-2; não foi estabelecida aprovação Motorola, autorização de redistribuição/uso, validação criptográfica da assinatura, nem contrato de autenticação. O artefato não foi executado nem enviado ao telefone. A decisão global permanece **NOT APPROVED**, e o transporte ativo e operações de escrita continuam desabilitados.


## Evidência adicional — Preloader e build XT2055-2 correlacionados

Uma publicação de serviço XT2055-2 relata o nome `preloader_blackjack_64.bin`, plataforma MT6765/HWCODE `0x0766`, product `blackjack_64` e build `QODS30.163-7-32`; o log descreve DA inicializado e leitura da tabela de partições. Outra publicação XT2055-2 identifica o mesmo build e Preloader. São evidências comunitárias de associação operacional, não documentação Motorola, hash do arquivo realmente carregado ou autorização para reproduzir o fluxo.

Uma referência pública independente publica SHA-256 `57606664213ce6111829ee5ffbd9d521ad7a58fc6f260a7593779ac4fc796ad9` para um arquivo com esse nome. O ZIP de firmware investigado não está disponível no workspace atual, portanto a comparação byte a byte com o payload do firmware não foi realizada.

Referências:
- https://forum.gsmhosting.com/vbb/f970/post-here-all-successfully-repaired-phones-ultimate-multi-tool-3307413-print/index512.html
- https://hostingunlock.com/threads/frp-moto-g8-power-lite-xt2055-2-cuenta-google-nueva-seguridad-unlockto.73729/
- https://tria.ge/250923-s5rf6acn2v/static1

**Consequência:** a correlação do Preloader com o build está mais forte, mas G2/G3/G4 permanecem não satisfeitos. Nenhum bypass, handshake, upload de DA ou escrita foi implementado; decisão **NOT APPROVED** inalterada.
