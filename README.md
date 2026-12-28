# BTPlayer

Player de estudo para guitarra em Rust e GPUI. O áudio passa pelo FFmpeg, Bungee Basic e CPAL. O mpv exibe o vídeo em uma janela separada e acompanha a posição do áudio.

## Linux com Nix

Na raiz do projeto, execute `nix-shell --run 'cargo run --locked'`. O ambiente inclui FFmpeg, mpv e as dependências do GPUI. O desktop precisa de Vulkan e de uma saída de áudio padrão. Para os seletores de arquivos, use um portal de desktop compatível ou arraste os arquivos para a janela.

## macOS e Linux sem Nix

Você precisa de Rust 1.100 ou mais recente, FFmpeg com ffprobe, mpv, curl e tar. No macOS, instale o Xcode com as ferramentas Metal. No Linux, instale também pkg-config e as bibliotecas de desenvolvimento de ALSA, Fontconfig, FreeType, Wayland, XCB e xkbcommon, além do carregador Vulkan.

```sh
BUNGEE_LIBRARY="$(./scripts/bungee)" cargo run --locked
```

O script baixa o [Bungee Basic 2.4.43](https://github.com/bungee-audio-stretch/bungee/releases/tag/v2.4.43), verifica o SHA-256 e guarda a biblioteca no cache local. As arquiteturas suportadas são ARM64 e x86-64. Para usar uma cópia local dessa versão, defina `BUNGEE_LIBRARY` com o caminho absoluto da biblioteca.

A interface usa a fonte **DotMatrix Sans** instalada no sistema. O projeto não inclui os arquivos da fonte. O visor de sete segmentos é desenhado pelo GPUI.

## Como estudar um trecho

1. Adicione arquivos ou uma pasta pelos botões da playlist, arrastando para a janela ou passando caminhos como argumentos. A busca em pastas percorre as subpastas e ignora mídias com menos de 15 segundos. A abertura direta aceita trechos mais curtos.
2. Clique em uma faixa para selecionar ou dê dois cliques para tocar. Clique ou arraste na waveform para marcar o início. Se a música já estiver tocando, ela continua a partir desse ponto.
3. Pressione espaço para tocar ou pausar. Ao tocar novamente, a música volta à marca de início. No fim da faixa, o player para nessa marca.
4. Arraste os controles para cima ou para baixo ou use a roda do mouse. Dois cliques restauram o valor padrão. A velocidade vai de 25% a 150%, a transposição de −12 a +12 semitons e a afinação fina de −50 a +50 cents.
5. Use Ctrl+F ou Cmd+F para buscar na coleção aberta. Enter encerra a digitação e Esc limpa a busca. Previous e Next percorrem os resultados na ordem exibida.

Na janela de vídeo, espaço controla a reprodução e dois cliques alternam a tela cheia. Fechar o vídeo mantém o áudio. Use **Open Video** para reabrir a janela.

## Como organizar as músicas

Toda importação entra em **AllMusic**, mesmo com outra coleção aberta. Ao abrir uma biblioteca antiga, o player preserva as faixas e os ajustes em AllMusic. Cada coleção tem a própria ordem, enquanto velocidade, afinação e marca de início valem para todas.

- Use ↑ e ↓ para percorrer as faixas visíveis sem interromper o áudio. Enter toca a faixa destacada. No seletor de coleções, ↑ e ↓ navegam pela lista, Enter abre a coleção e Esc cancela.
- No menu do botão direito de uma faixa, use ↑ e ↓ para escolher uma coleção e Enter para incluir ou remover as faixas selecionadas.
- Use o **+** ao lado do seletor ou Ctrl+Shift+N para criar uma coleção. No macOS, use Cmd no lugar de Ctrl.
- Clique com o botão direito em uma faixa e marque as coleções. **New Collection** já inclui as faixas selecionadas. Você também pode arrastar faixas até o seletor e soltá-las sobre uma coleção.
- Use Ctrl+clique para adicionar ou remover faixas da seleção, Shift+clique para selecionar um intervalo e Ctrl+A para selecionar as faixas visíveis. Um traço na caixa indica que apenas parte da seleção pertence à coleção. Clique para incluir todas. Esc fecha o menu ou limpa a seleção.
- Com a busca vazia, arraste as faixas para mudar a ordem. No seletor, arraste as coleções ou clique com o botão direito para renomear ou excluir. AllMusic fica sempre no topo.
- O botão × remove uma faixa e Delete remove a seleção. Dentro de uma coleção, as faixas continuam em AllMusic. Em AllMusic, o player pede confirmação antes de removê-las da biblioteca. Os arquivos permanecem no disco.

Você pode trocar de coleção sem interromper o áudio. Se a música atual estiver fora da lista visível, Next carrega a primeira faixa e Previous carrega a última.

## Dados salvos

O player salva as coleções, a última coleção aberta, a faixa selecionada e os ajustes de cada faixa em `$XDG_CONFIG_HOME/btplayer/playlist.json` no Linux (por padrão, `~/.config/btplayer/playlist.json`) e em `~/Library/Application Support/btplayer/playlist.json` no macOS. Ao reabrir, a faixa fica pausada. O áudio da faixa selecionada é decodificado por inteiro em memória, cerca de 23 MB por minuto.

## Verificação

Dentro do ambiente configurado, use `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings` e `cargo test --locked`. Os testes de vídeo usam o mpv sem saída gráfica. Para incluir os testes de saída de áudio, execute `cargo test --locked -- --include-ignored` com uma saída padrão disponível.

Após os testes do Cargo, execute `tests/niri-collections.sh` para verificar a seleção filtrada, a criação de uma coleção e a remoção de faixas. O teste `tests/niri-resize.sh` verifica o redimensionamento de uma janela flutuante durante o arraste. Ambos usam `xvfb-run`, `xdotool` e `jq` em sessões isoladas do Niri.
