# Quality Ultra Turbo V47
- RAW PDF original para a fila KONICA 558e - Preto e branco com driver 558SeriesPCL. Um job Winspool, sem rasterizar no PC.
- Somente documento completo A4, PDF 1.0–1.7 sem edições, com layout Ajustar/automático, uma cópia e frente simples; sem opções especiais de driver.
- A fila deve ter padrão A4, uma cópia, frente simples. Configure a própria impressora em simplex também: RAW não altera defaults do firmware.
- Outros casos continuam no caminho V46 BAT 600 DPI ou na rota normal da impressora; nenhuma repetição automática se um envio RAW for incerto.
- Todas as filas começam com Apenas frente; frente e verso continua disponível manualmente.
- Mantenha QualityRaw558e.exe ao lado de target/release/pdfcraft.exe. Não necessita CMD.
- O BAT de teste de 23/12/2026 confirmou fisicamente um PDF de uma página. O teste de 200 páginas no CI valida elegibilidade de software, não a saída física. Teste um PDF multipágina antes de imprimir livros de clientes.
- PDFCRAFT_RAW_558E=0 desabilita apenas a rota RAW.
