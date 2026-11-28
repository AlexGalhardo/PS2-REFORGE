# Tradeoffs: linguagem, arquitetura do engine e ordem dos consoles (2026-11-28)

## Resumo

- **Rust em tudo o que é novo; C++ só onde já existe e funciona.** O engine de PS2 (76 mil linhas de C++) fica em C++ e é substituído módulo a módulo só com medição. O suporte a PSP nasce em Rust.
- **Três exceções a "Rust por padrão" se justificam e pedem ADR cada uma:** o engine de PS2 herdado, o código C que o recompilador emite para o clang compilar, e bibliotecas maduras em C por FFI (SDL para janela e controles, FFmpeg para codecs).
- **Arquitetura recomendada: híbrida em camadas.** Uma plataforma comum (o que já existe), um contrato de engine independente de console, um kit de recompilação MIPS em Rust extraído quando o segundo console chegar, e um runtime por console. Nem "só orquestrar engines de terceiros", nem "reescrever tudo num engine universal".
- **Ordem recomendada:** PS2 jogável no Windows, depois PS2 em Linux e macOS, depois PSP no desktop, depois exportação para Android começando por PSP. N64 e Xbox 360 só como engines externos por jogo, se houver demanda. O resto fica fora.
- **A licença decide quanto código pode ser portado.** Com o projeto em GPL-3.0-or-later, PCSX2, PPSSPP e Dolphin viram fontes de porte; sem isso, só Play!, os recomps MIT, os SDKs abertos e especificações.
- A seção 6 lista o que é inviável ou não recomendado, e por quê.

## 1. Rust ou C++ por componente

| Componente | Recomendação | Por quê | Exceção a registrar |
| --- | --- | --- | --- |
| Launcher, CLI, core, jobs, armazenamento | **Rust** (existe) | Já está pronto, testado e sem `unsafe` | — |
| Formatos de disco e contêiner (ISO 9660, CHD, CSO, PBP) | **Rust** | Entrada não confiável: é onde a segurança de memória mais paga. A crate `chd` já é usada | — |
| Decifragem de executáveis (PSP) | **Rust** | AES e CMAC têm crates maduras; as chaves vêm do usuário | Dependências novas (`aes`, `cmac`) |
| Análise: decodificador, descoberta de funções, tabelas de salto | **Rust** | Código novo, puro, testável por propriedade. O `rabbitizer` (MIT, C) serve de oráculo independente nos testes | `rabbitizer` como dependência só de desenvolvimento |
| Representação intermediária e emissor de código | **Rust** | É o coração de um recompilador próprio; Rust dá enums e exaustividade que evitam classes inteiras de erro | — |
| Código gerado para o jogo | **C** (emitido pelo recompilador em Rust) | Todo recompilador que funciona emite C ou C++ e deixa o clang otimizar. Emitir Rust torna a compilação muitas vezes mais lenta sem ganho: o código gerado é mecânico | O artefato gerado é C; o gerador é Rust |
| Back-end sem compilador externo | **Rust (Cranelift), adiado** | Tiraria o clang da máquina do usuário. Gera código pior que o LLVM e só emite objeto relocável: ainda precisa de linker ou de carregador próprio (pesquisa anterior do projeto). Só depois de um spike medido | — |
| Runtime de PS2 (kernel HLE, IOP, VUs, GS, SPU2, IPU) | **C++ (herdado)** | Existe, roda jogos, tem 76 mil linhas. Reescrever antes de medir seria trocar um engine que funciona por uma promessa | Sim: ADR-0003 e ADR-0014 |
| Runtime de PSP (HLE `sce*`, GE, VFPU, áudio) | **Rust** | Não há base madura e permissiva para herdar; começa-se do zero de qualquer forma | — |
| Renderer | **Rust com wgpu** para PSP; **WGSL atual** para o GS | Um só código para Direct3D 12, Vulkan e Metal. Os shaders WGSL do GS de PS2 rodam tanto no wgpu-native (C++) quanto no wgpu (Rust): é a ponte natural para migrar o lado do host depois | — |
| Janela, controles e gamepad do jogo | **SDL por FFI** | Banco de dados de controles, vibração, ciclo de vida no Android, anos de casos de borda. As alternativas em Rust (`winit`, `gilrs`) cobrem menos, principalmente no Android | Sim: biblioteca C madura |
| Saída de áudio | **Rust (`cpal`)**, ou a do SDL se ele já estiver ligado | Evitar duas pilhas de áudio; decide-se junto com a linha de cima | — |
| Codecs (ATRAC3, ATRAC3+, H.264, MPEG-2) | **FFmpeg por FFI** | Não existe decodificador ATRAC3+ maduro em Rust [inferência: nenhuma crate do tipo apareceu na pesquisa]. Reimplementar codecs é meses de trabalho sem valor para o produto | Sim: biblioteca C, licença LGPL, exige ADR de licença |
| Shell do Android | **Rust com `NativeActivity`** mais o mínimo de Gradle e manifesto | Gradle é inevitável para empacotar; Kotlin só se uma API de sistema exigir | Arquivos de build do Android |
| Scripts de release e de design | **Python** (existe) | Fora do produto | — |

Regras que saem da tabela:

1. **Uma fronteira FFI por biblioteca, numa crate dedicada**, que é o único lugar com `unsafe` (regra `ffi.md`, ADR-0006). O `forbid(unsafe_code)` do resto do workspace fica.
2. **Nada de C++ novo escrito à mão fora do engine de PS2.** Correções no engine, sim; subsistemas novos, não.
3. **Substituir um módulo C++ por Rust exige paridade medida** (regra de paridade do ADR-0014): mesmo resultado em fixtures, teste negativo que prova que a comparação falha, caminho antigo mantido até passar.

## 2. Arquitetura do engine: três opções

| | A. Plataforma sobre engines de terceiros | B. Engine universal próprio em Rust | C. Híbrida em camadas |
| --- | --- | --- | --- |
| Ideia | O Reforgeon orquestra um engine externo por console | Um recompilador e um runtime próprios para todos os consoles | Plataforma comum, contrato de engine genérico, kit MIPS compartilhado, runtime por console |
| Tempo até o segundo console | Curto, se existir engine pronto | Longo | Médio |
| Qualidade | Limitada pelo engine mais fraco; para PSP, hoje, "um jogo" | Alta em tese | Controlada por nós onde importa |
| Licenças | Uma por engine; mistura difícil de explicar | Uma só | Uma só, com o engine de PS2 mantendo os avisos MIT |
| Toolchain do usuário | Uma por engine | Uma | Uma, compartilhada |
| Risco | Depender de projetos de um autor, com um a três meses de vida | Escopo: é o projeto de vários anos que o gate G1 a G8 existe para evitar | Duas linguagens no runtime de PS2 por um bom tempo |
| Rust por padrão | Não | Sim | Sim para o que é novo |

**Recomendação: C.** A opção A é o que o projeto faz hoje com PS2 e tem um teto: não há engine de PSP para orquestrar que entregue o produto. A opção B ignora que existe um engine de PS2 funcionando. A opção C usa o que funciona e constrói em Rust só o que falta.

### 2.1 As camadas

```mermaid
flowchart TB
    subgraph plat[Plataforma comum, Rust, existe]
        app[Launcher e CLI]
        core[Core: biblioteca, jobs, settings, saves, relatórios]
    end
    subgraph contract[Contratos independentes de console, Rust, a generalizar]
        console[Registro de consoles:<br/>identificar, analisar, modelo de saves]
        engine[Contrato de engine v2:<br/>protocolo estruturado, capacidades, alvos]
    end
    subgraph kit[Kit de recompilação MIPS, Rust, novo]
        dec[Decodificadores R5900, Allegrex, R3000]
        disc[Descoberta de funções e tabelas de salto]
        emit[IR e emissor de C]
        interp[Interpretador de reserva]
    end
    subgraph host[Camada de host, Rust mais FFI, nova]
        gfx[wgpu]
        io[Janela, controles, áudio]
        pack[Toolchains e empacotamento por alvo]
    end
    subgraph rt[Runtime por console]
        ps2[PS2: engine C++ herdado]
        psp[PSP: runtime novo em Rust]
    end
    app --> core --> console
    core --> engine
    engine --> ps2
    engine --> psp
    psp --> kit
    psp --> host
    ps2 -. migração gradual .-> kit
    ps2 -. migração gradual .-> host
```

1. **Plataforma comum.** O que já existe. Só perde as suposições de PS2 (seção 5 de `00-estado-atual.md`).
2. **Registro de consoles.** Um `trait` por console para identificar o disco, analisar o executável e descrever saves e controles. `reforge-disc` vira leitor de contêineres; a identidade de PS2 vira a primeira implementação.
3. **Contrato de engine v2.** Três mudanças:
   - **Protocolo estruturado.** Eventos em JSON Lines com versão, no lugar da leitura de linhas `== [n/6]`. Estágios passam a ser dados que o engine declara.
   - **Capacidades.** O engine declara consoles, hosts e alvos que atende, se precisa de compilador e qual modo de execução usa.
   - **Hóspede, host e alvo separados.** *Hóspede* é o console de origem; *host* é onde o Reforgeon roda; *alvo* é para onde o jogo é construído. Construir para o próprio host e rodar é um caso; construir no Windows um APK para Android é outro, e nele "rodar" vira "exportar". Esta é a ideia mais útil da conversa com o ChatGPT.
4. **Kit de recompilação MIPS.** Extraído quando o PSP começar, não antes. O decodificador de Allegrex é escrito primeiro para o PSP; o de R5900 entra quando houver motivo medido para trocar o tradutor C++ do PS2.
5. **Camada de host.** Gráficos, áudio, controles, sistema de arquivos virtual, e o conhecimento de toolchain e empacotamento por alvo. É o que torna "mais um sistema operacional" um trabalho de uma vez só.
6. **Runtime por console.** Não se compartilha: o HLE do PSP e o hardware do PS2 não têm nada em comum além da CPU.

### 2.2 O que não fazer na arquitetura

- **Uma IR universal para MIPS, PowerPC, ARM e x86.** Cada família tem flags, ordem de bytes, vetores e ponto flutuante próprios. Uma IR que acomode todas vira o menor denominador comum ou um segundo LLVM. Compartilha-se dentro da família MIPS; outra família, se vier, ganha a sua.
- **Criar as crates antes da necessidade.** A regra YAGNI do projeto vale: nenhuma crate `reforge-isa-powerpc` vazia.
- **Plugins por biblioteca dinâmica com traits de Rust.** Rust não tem ABI estável. Engines continuam sendo processos com protocolo versionado; no Android, bibliotecas ligadas dentro do APK.
- **Trocar processo por FFI no desktop.** O processo filho isola entrada não confiável e código gerado. Só o Android obriga a abrir mão disso.

## 3. Ordem dos consoles e dos alvos

| Ordem | Entrega | Esforço | Retorno | Por que nesta posição |
| --- | --- | --- | --- | --- |
| 1 | **PS2 no Windows, jogável pelo launcher**, com o fluxo simples | M | Alto: é a promessa do produto, ainda não cumprida | Tudo depende disto. Um segundo console sem o primeiro funcionando dobra a superfície de bugs |
| 2 | **Generalização dos contratos** (registro de consoles, contrato de engine v2, nomes) | M | Habilitador | Mais barato agora, com um engine, do que depois, com dois. Não muda comportamento |
| 3 | **PS2 no Linux**, depois **macOS** | M cada | Alto: Steam Deck; Mac com mantenedor no upstream | O engine já roda nos dois segundo o autor; falta fixar toolchain e portar a preparação |
| 4 | **PSP no Windows**: contêineres, decifragem, decodificador, emissor, HLE mínimo, GE em wgpu, até um jogo jogável | G | Alto: valida a plataforma como multi-console e cria o kit em Rust | Segundo console mais simples, mesma família de CPU, melhor candidato a Android |
| 5 | **PSP no Linux e macOS** | P a M | Médio | Quase de graça se o runtime nascer em wgpu |
| 6 | **Exportação para Android: PSP** | G | Alto: é o alvo que mais diferencia o produto | Só faz sentido com um runtime portátil e leve; cria o modelo de build cruzado e APK |
| 7 | **Android: PS2** | GG | Alto, incerto | Depende de medir o GS e o interpretador em celular. Pode terminar em "não" |
| 8 | **N64 ou Xbox 360 como engine externo por jogo** | G cada | Médio | Só com demanda: muda o produto de "recompilador" para "também catálogo de ports" |
| 9 | **PS1** | G | Baixo | Reaproveita o kit MIPS; pouca gente precisa |

Critério de desempate usado: **o que valida mais hipóteses por unidade de esforço**. A posição 4 antes da 6 e a 6 antes da 7 seguem dele: PSP no desktop prova o kit; PSP no Android prova o modelo de exportação num caso que cabe no hardware; só então se gasta no caso difícil.

Uma ordem alternativa defensável é pôr o **Android com PS2 primeiro**, por ser o pedido original mais chamativo. Não recomendo: junta o alvo mais difícil com o console mais difícil antes de existir um jogo jogável no desktop.

## 4. Licença e o que ela libera

O mantenedor escolheu levar o projeto para GPL-3.0 (ADR-0013, ainda em rascunho e não aceito). O efeito prático sobre as bases de código, supondo `GPL-3.0-or-later` para o código do projeto:

| Fonte | Licença | Projeto permissivo (hoje) | Projeto GPL-3.0-or-later |
| --- | --- | --- | --- |
| Engine de PS2 atual | MIT | Porte permitido, mantendo os avisos | Idem |
| Play! | BSD-2-Clause | Porte permitido, com o aviso | Idem |
| `sp00nznet/psprecomp`, `PSPRecomp`, N64Recomp, XenonRecomp, RT64 | MIT | Porte permitido | Idem |
| PSPSDK, uOFW | BSD, MIT | Porte permitido | Idem |
| PCSX2 | GPL-3.0-or-later | Só oráculo e auditoria | **Porte permitido** |
| PPSSPP | GPL-2.0-or-later | Só oráculo e auditoria | **Porte permitido** (usado sob a versão 3) |
| Dolphin | GPL-2.0-or-later | Só oráculo | **Porte permitido** |
| Nakagawa-Recomp, N64ModernRuntime, PS2Recomp | GPL-3.0 | Só leitura restrita | **Porte permitido** |
| paraLLEl-GS | LGPL-3.0 | Ligação dinâmica possível, com ADR | Compatível |
| FFmpeg | LGPL-2.1-or-later | Ligação dinâmica possível, com ADR | Compatível |
| ps2sdk | AFL-2.0 | Nunca copiar | **Nunca copiar** (a FSF lista a AFL como incompatível com a GPL) |
| RPCS3, shadPS4, Vita3K | GPL-2.0 (variante não verificada) | Só oráculo | **Verificar por arquivo**: GPL-2.0-only é incompatível com GPL-3.0 |
| DuckStation | CC BY-NC-ND 4.0 | Nunca | Nunca |
| `psxrecomp` | PolyForm Noncommercial | Nunca | Nunca |
| pspautotests | sem licença | Só uso local | Só uso local |

Leitura:

- **A GPL compra velocidade no PSP mais que no PS2.** No PS2 o engine MIT já existe; o que o PCSX2 ofereceria é comportamento de GS, SPU2 e IPU. No PSP não há engine pronto, e o HLE do PPSSPP é exatamente a parte cara.
- **A GPL tem preço.** Quem reusar o código do Reforgeon terá de seguir a GPL; a extensão de GH3 e as crates deixam de ser permissivas; e o runtime ligado a cada jogo construído passa a ser GPL. Isso não afeta quem só joga, porque o projeto não distribui jogos construídos e a GPL não impõe condições a quem não distribui.
- **Portar não é copiar e colar.** Cada arquivo portado carrega aviso, origem, commit e data (regras do ADR-0013). Com agentes escrevendo código, a disciplina de proveniência tem de ser verificável por ferramenta, ou a base perde a rastreabilidade em semanas.
- **Mesmo com GPL, clean-room continua sendo o padrão quando a fonte permissiva existe.** A regra do mantenedor ("na dúvida, estude e reimplemente") e a do ADR-0013 ("use uma fonte permissiva equivalente quando houver") coincidem.

Nada aqui é parecer jurídico. O ADR-0013 lista as perguntas para um advogado.

## 5. Riscos transversais

| Risco | Probabilidade | Impacto | Mitigação |
| --- | --- | --- | --- |
| Escopo: "universal" vira dez frentes abertas e nenhuma jogável | Alta | Crítico | Marcos com saída verificável; um console novo só começa com o anterior jogável |
| O engine de PS2 herdado tem defeitos que ninguém da equipe entende | Média | Alto | Importar para o repositório, cobrir com testes e sanitizers antes de mexer; manter o pin antigo |
| Desempenho pior que o emulador | Alta | Médio | Medir contra PCSX2 e PPSSPP desde o primeiro jogo; não prometer velocidade |
| Proveniência contaminada por código gerado por IA | Média | Crítico | Registro de proveniência obrigatório e conferido por ferramenta; revisão separada de licença |
| Chaves e proteção de cópia | Média | Crítico | O usuário fornece chaves e dumps; nada cifrado é contornado pelo projeto por conta própria; ADR por console |
| Android consome meses e termina inviável para PS2 | Média | Alto | Começar por PSP; spike medido antes de comprometer o PS2 |
| Custo de plataforma (Apple, aparelhos de teste) | Certa | Baixo | US$ 99 por ano; dois ou três aparelhos Android de faixas diferentes |
| Dependência de bibliotecas C por FFI abre `unsafe` | Certa | Médio | Uma crate por biblioteca, API segura pequena, testes e revisão de segurança |
| Mantenedor único | Certa | Alto | Documentos que permitem retomar sem a conversa; épicos autocontidos |

## 6. Inviável ou não recomendado

### 6.1 Inviável hoje

| Item | Por quê |
| --- | --- |
| **Recompilação estática pura para qualquer jogo** | Saltos indiretos, código carregado depois e código gerado em runtime não são resolvíveis só com análise estática. Todo projeto que roda jogos comerciais sem configuração por jogo tem fallback em runtime. Prometer "100% estático" seria falso |
| **Compilar o jogo no próprio aparelho Android** | O Android impede executar arquivos gravados pelo app e a Play proíbe baixar código executável (`01-viabilidade-por-plataforma.md`, seção 2.4). Não há como rodar um compilador baixado |
| **PS3 como recompilador genérico** | Duas arquiteturas de CPU que precisam de sincronização fina, GPU com shaders, executáveis cifrados. O melhor emulador levou mais de uma década e já usa compilação antecipada com cache |
| **Xbox 360 no Android** | Não existe runtime nem renderer portátil; os existentes são centrados em Direct3D 12 |
| **Um engine de PSP pronto para orquestrar** | Os que existem estão em "um jogo": não há o que integrar que entregue o produto |

### 6.2 Não recomendado

| Item | Por quê |
| --- | --- |
| **Switch, Switch 2, PS5 e Xbox Series** | Consoles à venda, proteção ativa e fabricantes que litigam. O histórico recente de emuladores de Switch é o pior precedente do setor. O risco recai sobre o mantenedor, pessoa física, e não há ganho técnico que o compense |
| **PS4** | Em PC, a CPU já é a mesma: o trabalho é traduzir APIs, que é o que o emulador faz. Em ARM, é tradução completa de x86-64. Pacotes cifrados. Pouco a ganhar |
| **Distribuir jogos construídos, em qualquer formato, inclusive APK** | Contêm código e dados do jogo. Fere a regra de legalidade e, na Play, a política da loja |
| **Embutir chaves de decifragem** (KIRK do PSP, chave comum do Wii, chaves de XEX) | A regra do projeto diz que chaves vêm do usuário. "Chaves públicas que outro projeto também distribui" não muda quem responde por distribuí-las |
| **Portar código de DuckStation, `psxrecomp`, NWiiRecomp, ps2sdk ou pspautotests** | Licenças que proíbem derivados ou uso comercial, incompatíveis com a GPL, ou inexistentes |
| **Reescrever o engine de PS2 em Rust de uma vez** | 76 mil linhas que funcionam, sem medição que aponte qual módulo ganharia com a troca. O caminho é módulo a módulo, com paridade |
| **IR universal para todas as famílias de CPU desde já** | Seção 2.2. Custa meses antes do primeiro benefício |
| **Trocar a persistência por SQLite e adotar Tokio**, como sugere a conversa com o ChatGPT | O projeto tem arquivos JSON e TOML com esquema versionado, escrita atômica e recuperação testados, e não tem I/O assíncrono que justifique um runtime. Seria trocar o que funciona |
| **Prometer desempenho melhor que o dos emuladores** | O engine atual é mais lento que o PCSX2 nas cenas medidas pelo próprio autor. O valor do produto é o programa nativo por jogo, os mods e a experiência |
| **iOS** | Não está entre os alvos pedidos; sem JIT e sem instalação livre de apps, o custo é desproporcional |
| **Windows ARM64 para o engine agora** | As ferramentas fixadas são x64 e não há hardware de teste. O launcher já compila; o engine espera demanda |
| **N64 e Xbox 360 como prioridade** | São ports artesanais por jogo, com símbolos de projetos de decompilação. Integrá-los muda o produto para catálogo de ports. Possível depois, não antes de PS2 e PSP |
| **Engine de terceiros GPL de PSP como base definitiva** (Nakagawa) | É o produto mais parecido, mas tem um autor, um jogo e é centrado em Windows. Serve de estudo e, com o projeto em GPL, de fonte de porte; não de fundação |

## 7. Não verificado

- Tempo de compilação de código Rust emitido contra C emitido, no volume de um jogo: a afirmação da seção 1 vem do padrão observado nos recompiladores existentes, que emitem C ou C++, e de conhecimento geral sobre o `rustc`, não de medição própria.
- A ausência de decodificador ATRAC3+ em Rust: não apareceu na pesquisa, mas não houve busca exaustiva no crates.io.
- Se os shaders WGSL do engine rodam sem mudança no wgpu em Rust: plausível por ser a mesma implementação, não testado.
- As estimativas de esforço: nenhum spike foi feito nesta etapa.
