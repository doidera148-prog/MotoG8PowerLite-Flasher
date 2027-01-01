# MotoG8PowerLite-Flasher

Aplicativo de manutenção para Motorola Moto G8 Power Lite (XT2055-2 / MT6765), construído sobre o **MTKClient upstream integral**.

## Motor

O MTKClient é mantido sem cópia parcial ou alterações locais como submódulo Git em `vendor/mtkclient`.

- Upstream: https://github.com/bkerler/mtkclient
- Revisão fixada: `f591dcffa90684ea6e6973c373dd06a8a0a5c640`
- Versão declarada upstream: 2.1.4
- Licença: GNU GPL-3.0

## Clonagem

```sh
git clone --recurse-submodules https://github.com/doidera148-prog/MotoG8PowerLite-Flasher.git
```

Para inicializar o submódulo em clone existente:

```sh
git submodule update --init --recursive
```

## Ambiente Python do motor

Consulte as instruções upstream para dependências nativas e drivers de cada sistema operacional:

- [Instalação upstream](https://github.com/bkerler/mtkclient/blob/f591dcffa90684ea6e6973c373dd06a8a0a5c640/README-INSTALL.md)
- [Uso upstream](https://github.com/bkerler/mtkclient/blob/f591dcffa90684ea6e6973c373dd06a8a0a5c640/README-USAGE.md)

Em Linux, a instalação Python pode ser feita em ambiente virtual isolado:

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install --upgrade pip
python -m pip install ./vendor/mtkclient
```

O comando acima instala o pacote upstream e suas dependências declaradas. Não execute comandos de operação no aparelho sem validar previamente o modelo e o escopo.

## Arquitetura do aplicativo

- MTKClient permanece como motor completo; não duplicar protocolos, parsers, transporte ou lógica de DA.
- Tauri/Vanilla JS será a camada de interface.
- A integração usará adaptador local tipado, sem shell arbitrário vindo da UI.
- A compatibilidade específica XT2055-2/MT6765 será demonstrada por testes separados; suporte genérico ao SoC não basta.

A API completa do MTKClient inclui operações potencialmente destrutivas. A interface deste projeto não deve expor comandos arbitrários, escrita/erase, memória arbitrária, payloads ou rotinas de contorno de autenticação.

## Licenças

O código upstream e seus avisos permanecem no submódulo. Distribuições do motor e de trabalhos derivados devem cumprir a GPL-3.0, inclusive disponibilização do código-fonte correspondente nos termos da licença.

Consulte [docs/MTKCLIENT_INTEGRATION_AUDIT.md](docs/MTKCLIENT_INTEGRATION_AUDIT.md).
