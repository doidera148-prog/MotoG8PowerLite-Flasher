# MotoG8PowerLite-Flasher

Aplicativo de manutenção para Motorola Moto G8 Power Lite (XT2055-2 / MT6765), construído sobre o **MTKClient upstream integral**.

## Motor

O MTKClient permanece sem cópia parcial ou alterações locais como submódulo Git em `vendor/mtkclient`.

- Upstream: https://github.com/bkerler/mtkclient
- Revisão fixada: `f591dcffa90684ea6e6973c373dd06a8a0a5c640`
- Versão declarada upstream: 2.1.4
- Licença: GNU GPL-3.0

## Clonagem e ambiente Python

```sh
git clone --recurse-submodules https://github.com/doidera148-prog/MotoG8PowerLite-Flasher.git
cd MotoG8PowerLite-Flasher
python3 -m venv .venv
. .venv/bin/activate
python -m pip install --upgrade pip
python -m pip install ./vendor/mtkclient
```

Consulte as [instruções oficiais de instalação](https://github.com/bkerler/mtkclient/blob/f591dcffa90684ea6e6973c373dd06a8a0a5c640/README-INSTALL.md) para dependências nativas e drivers por sistema operacional.

## Adaptador atual

Diagnóstico local, sem acesso ao dispositivo:

```sh
python app/adapter/mtkclient_adapter.py doctor
```

O adaptador valida a distribuição instalada e a presença de dependências. Não enumera USB, não abre portas, não executa handshake e não chama comandos de operação do MTKClient.

## Arquitetura

- MTKClient permanece como motor upstream; não duplicar protocolos, parsers ou transporte.
- Tauri/Vanilla JS será a interface.
- O adaptador usa operações enumeradas e saída JSON; não aceita shell strings ou comandos arbitrários do frontend.
- Próximas integrações de dispositivo serão desenvolvidas separadamente, com escopo explícito e validação de compatibilidade XT2055-2.

A presença de suporte genérico a MT6765 não comprova compatibilidade com o XT2055-2, sua revisão de placa ou seu firmware. Operações que alteram dados precisam de validação específica e autorização.

## Licenças

O código upstream e seus avisos permanecem no submódulo. Distribuições do motor e trabalhos derivados devem cumprir a GPL-3.0.

Consulte [docs/MTKCLIENT_INTEGRATION_AUDIT.md](docs/MTKCLIENT_INTEGRATION_AUDIT.md).
