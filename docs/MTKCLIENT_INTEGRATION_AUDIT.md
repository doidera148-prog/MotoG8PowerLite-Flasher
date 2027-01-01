# Auditoria de integração do MTKClient

## Revisão e licença

- Upstream: https://github.com/bkerler/mtkclient
- Revisão fixada: `f591dcffa90684ea6e6973c373dd06a8a0a5c640`
- Versão declarada: 2.1.4
- Licença: GPL-3.0
- O upstream é uma aplicação Python com CLI e GUI PySide6; não é uma biblioteca Rust nativa.

## Riscos e decisões

1. O upstream contém funcionalidades com efeitos no dispositivo. A integração não deve expor uma passagem arbitrária de argumentos da UI para a CLI.
2. A GUI PySide6 não será iniciada dentro da janela Tauri; Tauri continua sendo a única shell gráfica.
3. O submódulo é tratado como código upstream imutável. Customizações ficam em `app/`.
4. A instalação Python é isolada em virtualenv; não se mistura com dependências Rust.
5. Presença de pacote/dependências não prova comunicação com BROM/Preloader nem compatibilidade específica do XT2055-2.

## Adaptador implementado

`app/adapter/mtkclient_adapter.py` oferece somente `doctor`, com JSON versionado. Ele consulta metadados da distribuição Python e presença de módulos via `importlib.util.find_spec`.

Garantias verificáveis:
- Operação permitida enumerada: somente `doctor`.
- Não usa subprocess, shell, rede, USB, serial ou APIs internas do MTKClient.
- Não importa módulos do motor.
- Não envia bytes ao dispositivo nem invoca operações de memória/partição.
- Retorna `device_io_performed: false` e limitações explícitas.
- Exit code 0 somente quando a versão esperada e todas as dependências listadas estão presentes; caso contrário, exit code 2.

A lista de dependências é um diagnóstico de presença de módulos, não uma prova de compatibilidade de driver ou funcionamento.

## Testes

Testes unitários verificam modo read-only, distribuição ausente e versão divergente. O workflow também compila os fontes upstream e o adaptador.

## Próximo limite técnico

A integração seguinte deverá definir protocolo IPC com esquema versionado, timeout e cancelamento antes de adicionar qualquer acesso ao dispositivo. Inventário USB passivo deve ser uma capacidade separada do diagnóstico de pacote, sem handshake ou carregamento de DA.
