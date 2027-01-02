// BT8961B (MOONDROP MM3A 1.2.5) Ghidra 12.2 Headless Pre-Analysis Setup Script.
// Configures exact BT8961B RV32IMC memory blocks (XCOD, initialized .data, RAM relocated code,
// SRAM, initialized Mask ROM returning stubs, SFR), disables false Non-Returning heuristics,
// seeds all known symbols/anchors/caves/RAM addresses, and seeds RV32IMC call targets & sites.
//
// Script arguments:
//   args[0]: path to seed_symbols.tsv (addr_hex\tname\tkind\tis_func_entry\tdetail)
//   args[1]: path to cache directory containing ram_low.bin, ram_data.bin, ram_reloc.bin

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.lang.Register;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.symbol.SourceType;
import ghidra.program.model.symbol.SymbolTable;

import java.io.BufferedReader;
import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileReader;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

public class mm3a_setup_memory extends GhidraScript {

    private static final long XCOD_BASE = 0x10000000L;
    private static final long XCOD_CODE_SCAN_START = 0x1000B000L;
    private static final long XCOD_CODE_SCAN_END = 0x10092000L;
    private static final long RAM_RELOC_BASE = 0x00024000L;
    private static final long RAM_RELOC_END = 0x0002BC00L;
    private static final long MASK_ROM_BASE = 0x00080000L;
    private static final int MASK_ROM_SIZE = 0x00080000;
    private static final long BLUETRUM_TP_BASE = 0x00084800L;

    // Exact Bluetrum Mask ROM push millicode addresses (called via `jalr t0, tp, off`, return via `c.jr t0`)
    private static final long[] ROM_PUSH_ADDRS = {
        0x847A0L, 0x847C0L, 0x847DCL, 0x847E0L, 0x847F8L, 0x847FCL,
        0x84814L, 0x8482AL, 0x8483EL, 0x84850L, 0x84860L, 0x8486EL,
        0x8487AL, 0x84884L, 0x8488CL
    };

    private static class SeedEntry {
        final long addr;
        final String name;
        final String kind;
        final boolean isFuncEntry;

        SeedEntry(long addr, String name, String kind, boolean isFuncEntry) {
            this.addr = addr;
            this.name = name;
            this.kind = kind;
            this.isFuncEntry = isFuncEntry;
        }
    }

    @Override
    protected void run() throws Exception {
        String[] args = getScriptArgs();
        if (args.length < 2) {
            throw new IllegalArgumentException(
                "Usage: mm3a_setup_memory.java <seed_symbols.tsv> <cache_dir>"
            );
        }
        File seedFile = new File(args[0]);
        File cacheDir = new File(args[1]);

        setupMemoryMap(cacheDir);
        configureAnalyzers();
        configureTpRegisterContext();

        List<SeedEntry> seeds = loadSeeds(seedFile);
        Set<Long> knownFuncEntries = new HashSet<>();
        applySeedSymbols(seeds, knownFuncEntries);

        int[] counts = scanAndSeedRv32ImcCallTargets(knownFuncEntries);
        println(
            String.format(
                "[mm3a_setup_memory] Memory map ready; seeded %d symbols (%d func entries), %d call targets, %d caller sites.",
                seeds.size(),
                knownFuncEntries.size(),
                counts[0],
                counts[1]
            )
        );
    }

    private void configureAnalyzers() {
        // Bluetrum functions tail-jump to Mask ROM pop millicode (jalr zero, tp, 0xc2).
        // Disabling Non-Returning heuristics prevents Ghidra from falsely truncating callers
        // such as stock_audio_i2s_reset after stock_dac_clk_en(1).
        try {
            setAnalysisOption(currentProgram, "Non-Returning Functions - Discovered", "false");
        } catch (Exception ex) {
            // Option name may vary; post-script also clears NoReturn flags.
        }
        try {
            setAnalysisOption(currentProgram, "Non-Returning Functions - Known", "false");
        } catch (Exception ex) {
            // Ignore if unavailable.
        }
    }

    private void setupMemoryMap(File cacheDir) throws Exception {
        Memory mem = currentProgram.getMemory();

        MemoryBlock xcodBlock = mem.getBlock(toAddr(XCOD_BASE));
        if (xcodBlock != null) {
            if (!"XCOD".equals(xcodBlock.getName())) {
                xcodBlock.setName("XCOD");
            }
            xcodBlock.setRead(true);
            xcodBlock.setWrite(false);
            xcodBlock.setExecute(true);
        }

        ensureUninitializedBlock(mem, "SFR", 0x00000000L, 0x00004000L, true, true, false, true);
        ensureUninitializedBlock(mem, "RAM_SYS", 0x00010000L, 0x00004C00L, true, true, false, false);
        ensureInitializedBlockFromFile(
            mem, "RAM_LOW_INIT", 0x00014C00L, new File(cacheDir, "ram_low.bin"), true, true, false
        );
        ensureInitializedBlockFromFile(
            mem, "RAM_DATA", 0x00016000L, new File(cacheDir, "ram_data.bin"), true, true, false
        );
        ensureUninitializedBlock(mem, "RAM_PRE_RELOC", 0x00018000L, 0x0000C000L, true, true, false, false);
        ensureInitializedBlockFromFile(
            mem, "RAM_RELOC_CODE", 0x00024000L, new File(cacheDir, "ram_reloc.bin"), true, true, true
        );
        ensureUninitializedBlock(mem, "RAM_HEAP_BSS", 0x0002BC00L, 0x00044400L, true, true, false, false);
        ensureUninitializedBlock(mem, "RAM_STACK", 0x00070000L, 0x00010000L, true, true, false, false);

        // Initialize MASK_ROM with returning RV32C stubs:
        // - default `c.jr ra` (0x8082 -> bytes 82 80) for rom_pop_* and Mask ROM library routines
        // - `c.jr t0` (0x8282 -> bytes 82 82) for rom_push_* millicode called via `jalr t0, tp, off`
        ensureInitializedMaskRom(mem);
    }

    private void ensureInitializedMaskRom(Memory mem) throws Exception {
        Address start = toAddr(MASK_ROM_BASE);
        if (mem.getBlock(start) != null) {
            return;
        }
        byte[] romBytes = new byte[MASK_ROM_SIZE];
        for (int i = 0; i < MASK_ROM_SIZE; i += 2) {
            romBytes[i] = (byte) 0x82;
            romBytes[i + 1] = (byte) 0x80; // c.jr ra (ret)
        }
        for (long pushAddr : ROM_PUSH_ADDRS) {
            int off = (int) (pushAddr - MASK_ROM_BASE);
            if (off >= 0 && off + 1 < MASK_ROM_SIZE) {
                romBytes[off] = (byte) 0x82;
                romBytes[off + 1] = (byte) 0x82; // c.jr t0
            }
        }
        try (ByteArrayInputStream bais = new ByteArrayInputStream(romBytes)) {
            MemoryBlock block = mem.createInitializedBlock("MASK_ROM", start, bais, MASK_ROM_SIZE, monitor, false);
            block.setRead(true);
            block.setWrite(false);
            block.setExecute(true);
        }
    }

    private void ensureUninitializedBlock(
        Memory mem,
        String name,
        long start,
        long size,
        boolean read,
        boolean write,
        boolean execute,
        boolean isVolatile
    ) throws Exception {
        Address addr = toAddr(start);
        if (mem.getBlock(addr) != null) {
            return;
        }
        MemoryBlock block = mem.createUninitializedBlock(name, addr, size, false);
        block.setRead(read);
        block.setWrite(write);
        block.setExecute(execute);
        block.setVolatile(isVolatile);
    }

    private void ensureInitializedBlockFromFile(
        Memory mem,
        String name,
        long start,
        File dataFile,
        boolean read,
        boolean write,
        boolean execute
    ) throws Exception {
        Address addr = toAddr(start);
        if (mem.getBlock(addr) != null) {
            return;
        }
        if (!dataFile.isFile()) {
            throw new IllegalStateException("Missing initialized memory slice: " + dataFile.getAbsolutePath());
        }
        try (FileInputStream fis = new FileInputStream(dataFile)) {
            MemoryBlock block = mem.createInitializedBlock(name, addr, fis, dataFile.length(), monitor, false);
            block.setRead(read);
            block.setWrite(write);
            block.setExecute(execute);
        }
    }

    private void configureTpRegisterContext() {
        try {
            Register tpReg = currentProgram.getRegister("tp");
            if (tpReg == null) {
                return;
            }
            MemoryBlock xcod = currentProgram.getMemory().getBlock(toAddr(XCOD_BASE));
            if (xcod != null) {
                currentProgram.getProgramContext().setValue(
                    tpReg, xcod.getStart(), xcod.getEnd(), BigInteger.valueOf(BLUETRUM_TP_BASE)
                );
            }
            MemoryBlock ramReloc = currentProgram.getMemory().getBlock(toAddr(RAM_RELOC_BASE));
            if (ramReloc != null) {
                currentProgram.getProgramContext().setValue(
                    tpReg, ramReloc.getStart(), ramReloc.getEnd(), BigInteger.valueOf(BLUETRUM_TP_BASE)
                );
            }
        } catch (Exception ex) {
            println("[mm3a_setup_memory] Warning: unable to set tp register context: " + ex.getMessage());
        }
    }

    private List<SeedEntry> loadSeeds(File seedFile) throws Exception {
        List<SeedEntry> out = new ArrayList<>();
        try (BufferedReader br = new BufferedReader(new FileReader(seedFile, StandardCharsets.UTF_8))) {
            String line;
            while ((line = br.readLine()) != null) {
                if (line.isEmpty() || line.startsWith("#")) {
                    continue;
                }
                String[] parts = line.split("\t", -1);
                if (parts.length < 4) {
                    continue;
                }
                long addr = Long.decode(parts[0].trim());
                String name = parts[1].trim();
                String kind = parts[2].trim();
                boolean isFunc = "1".equals(parts[3].trim());
                out.add(new SeedEntry(addr, name, kind, isFunc));
            }
        }
        return out;
    }

    private void applySeedSymbols(List<SeedEntry> seeds, Set<Long> knownFuncEntries) throws Exception {
        SymbolTable symTable = currentProgram.getSymbolTable();
        Memory mem = currentProgram.getMemory();

        for (SeedEntry entry : seeds) {
            Address addr = toAddr(entry.addr);
            if (!mem.contains(addr)) {
                continue;
            }
            try {
                symTable.createLabel(addr, entry.name, SourceType.USER_DEFINED);
            } catch (Exception ex) {
                // Ignore duplicate labels at the same address.
            }

            if ("rom_stub".equals(entry.kind)) {
                disassembleSingleOrFlow(addr);
                if (getFunctionAt(addr) == null) {
                    createFunction(addr, entry.name);
                }
                continue;
            }

            if (entry.isFuncEntry) {
                knownFuncEntries.add(entry.addr);
                addEntryPoint(addr);
                disassembleSingleOrFlow(addr);
                resumePastBluetrumCustomOpcodes(addr, 256);
                if (getFunctionAt(addr) == null) {
                    createFunction(addr, entry.name);
                }
            } else if ("anchor".equals(entry.kind) && isValidCodeTarget(entry.addr)) {
                // Ensure every verified patch anchor instruction is disassembled (even after Bluetrum custom opcodes)
                disassembleSingleOrFlow(addr);
            }
        }
    }

    private void resumePastBluetrumCustomOpcodes(Address startAddr, int maxScanBytes) {
        // BT8961B mixes proprietary 16/32-bit custom opcodes inside standard RV32IMC functions
        // (e.g., 0x1001d6e8: 0xde07b7b3 inside stock_acm_i2s_reinit). Step past the custom
        // instruction (2 B if low 2 bits != 3 else 4 B) so the remaining basic blocks & calls
        // (e.g., 0x1001d6f8 stock_i2s_cfg_init, 0x1001d6fc stock_audio_i2s_reset) are recovered.
        Memory mem = currentProgram.getMemory();
        Address cur = startAddr;
        Address limit = startAddr.add(maxScanBytes);
        for (int hops = 0; hops < 6 && cur.compareTo(limit) < 0; hops++) {
            while (cur.compareTo(limit) < 0 && getInstructionAt(cur) != null) {
                ghidra.program.model.listing.Instruction insn = getInstructionAt(cur);
                if (insn.getFlowType().isTerminal()) {
                    return;
                }
                cur = cur.add(insn.getLength());
            }
            if (cur.compareTo(limit) >= 0) {
                return;
            }
            try {
                int half = mem.getShort(cur) & 0xFFFF;
                if (half == 0 || half == 0xFFFF) {
                    return;
                }
                int step = ((half & 0x3) == 0x3) ? 4 : 2;
                Address next = cur.add(step);
                if (next.compareTo(limit) >= 0 || !isPlausibleInsnStart(mem, next)) {
                    return;
                }
                disassembleSingleOrFlow(next);
                if (getInstructionAt(next) == null) {
                    return;
                }
                cur = next;
            } catch (Exception ex) {
                return;
            }
        }
    }

    private void disassembleSingleOrFlow(Address addr) {
        if (getInstructionAt(addr) != null) {
            return;
        }
        boolean ok = disassemble(addr);
        if (!ok || getInstructionAt(addr) == null) {
            // If linear flow fails on a nearby Bluetrum custom opcode, disassemble the single instruction at addr.
            AddressSet single = new AddressSet(addr, addr.add(3));
            DisassembleCommand cmd = new DisassembleCommand(addr, single, false);
            cmd.applyTo(currentProgram, monitor);
        }
    }

    private int[] scanAndSeedRv32ImcCallTargets(Set<Long> knownFuncEntries) throws Exception {
        Memory mem = currentProgram.getMemory();
        Map<Long, Integer> jal32Votes = new HashMap<>();
        Map<Long, Integer> cJalVotes = new HashMap<>();
        Set<Long> callerSitesForKnown = new HashSet<>();

        scanRegionForCalls(mem, XCOD_CODE_SCAN_START, XCOD_CODE_SCAN_END, knownFuncEntries, jal32Votes, cJalVotes, callerSitesForKnown);
        scanRegionForCalls(mem, RAM_RELOC_BASE, RAM_RELOC_END, knownFuncEntries, jal32Votes, cJalVotes, callerSitesForKnown);

        Set<Long> targetsToSeed = new HashSet<>();
        for (Map.Entry<Long, Integer> e : jal32Votes.entrySet()) {
            if (e.getValue() >= 1) {
                targetsToSeed.add(e.getKey());
            }
        }
        for (Map.Entry<Long, Integer> e : cJalVotes.entrySet()) {
            if (e.getValue() >= 2 || jal32Votes.containsKey(e.getKey())) {
                targetsToSeed.add(e.getKey());
            }
        }

        int targetCount = 0;
        for (Long target : targetsToSeed) {
            if (monitor.isCancelled()) {
                break;
            }
            Address addr = toAddr(target);
            if (!isPlausibleInsnStart(mem, addr)) {
                continue;
            }
            addEntryPoint(addr);
            disassembleSingleOrFlow(addr);
            targetCount++;
        }

        int callerCount = 0;
        for (Long site : callerSitesForKnown) {
            if (monitor.isCancelled()) {
                break;
            }
            Address addr = toAddr(site);
            disassembleSingleOrFlow(addr);
            if (getInstructionAt(addr) != null) {
                callerCount++;
            }
        }
        return new int[] { targetCount, callerCount };
    }

    private void scanRegionForCalls(
        Memory mem,
        long startVa,
        long endVa,
        Set<Long> knownFuncEntries,
        Map<Long, Integer> jal32Votes,
        Map<Long, Integer> cJalVotes,
        Set<Long> callerSitesForKnown
    ) throws Exception {
        int len = (int) (endVa - startVa);
        byte[] buf = new byte[len];
        mem.getBytes(toAddr(startVa), buf);

        for (int off = 0; off + 2 <= len; off += 2) {
            int h = (buf[off] & 0xFF) | ((buf[off + 1] & 0xFF) << 8);
            if (h == 0 || h == 0xFFFF) {
                continue;
            }
            long pc = startVa + off;

            // RVC c.jal imm (RV32C): funct3 = 001 (bits[15:13]), op = 01 (bits[1:0])
            if ((h & 0xE003) == 0x2001) {
                int imm = decodeCJalImm(h);
                long target = pc + imm;
                if (isValidCodeTarget(target)) {
                    cJalVotes.merge(target, 1, Integer::sum);
                    if (knownFuncEntries.contains(target)) {
                        callerSitesForKnown.add(pc);
                    }
                }
                continue;
            }

            // RV32I jal ra, imm (opcode=0x6F, rd=1 -> bits[11:0]=0x0EF) or tail-call jal x0, imm (0x06F)
            int low12 = h & 0x0FFF;
            if ((low12 == 0x00EF || low12 == 0x006F) && off + 4 <= len) {
                int w = h | ((buf[off + 2] & 0xFF) << 16) | ((buf[off + 3] & 0xFF) << 24);
                int imm = decodeJalImm(w);
                long target = pc + imm;
                if (isValidCodeTarget(target)) {
                    if (low12 == 0x00EF) {
                        jal32Votes.merge(target, 1, Integer::sum);
                    }
                    if (knownFuncEntries.contains(target)) {
                        callerSitesForKnown.add(pc);
                    }
                }
            }
        }
    }

    private static boolean isValidCodeTarget(long addr) {
        if ((addr & 1L) != 0L) {
            return false;
        }
        return (addr >= XCOD_CODE_SCAN_START && addr < XCOD_CODE_SCAN_END)
            || (addr >= RAM_RELOC_BASE && addr < RAM_RELOC_END);
    }

    private boolean isPlausibleInsnStart(Memory mem, Address addr) {
        try {
            int h = mem.getShort(addr) & 0xFFFF;
            return h != 0 && h != 0xFFFF;
        } catch (Exception ex) {
            return false;
        }
    }

    private static int decodeJalImm(int insn) {
        int imm20 = (insn >>> 31) & 1;
        int imm10_1 = (insn >>> 21) & 0x3FF;
        int imm11 = (insn >>> 20) & 1;
        int imm19_12 = (insn >>> 12) & 0xFF;
        int raw = (imm20 << 20) | (imm19_12 << 12) | (imm11 << 11) | (imm10_1 << 1);
        return (raw << 11) >> 11;
    }

    private static int decodeCJalImm(int h) {
        int b11 = (h >>> 12) & 1;
        int b4 = (h >>> 11) & 1;
        int b9_8 = (h >>> 9) & 3;
        int b10 = (h >>> 8) & 1;
        int b6 = (h >>> 7) & 1;
        int b7 = (h >>> 6) & 1;
        int b3_1 = (h >>> 3) & 7;
        int b5 = (h >>> 2) & 1;
        int raw = (b11 << 11) | (b10 << 10) | (b9_8 << 8) | (b7 << 7) | (b6 << 6)
            | (b5 << 5) | (b4 << 4) | (b3_1 << 1);
        return (raw << 20) >> 20;
    }
}
