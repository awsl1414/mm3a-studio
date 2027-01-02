// BT8961B (MOONDROP MM3A 1.2.5) Ghidra 12.2 Headless Post-Analysis Index Exporter.
// Exports all recovered functions (with parallel DecompInterface C pseudocode + compact RV32IMC
// disassembly + callers/callees), all ReferenceManager xrefs (code calls + data/RAM/SFR refs),
// all symbols, and metadata into a streaming NDJSON file for atomic Python SQLite/FTS5 ingestion.
//
// Script arguments:
//   args[0]: output path for ghidra_export.jsonl
//   args[1]: path to seed_symbols.tsv

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileOptions;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.framework.Application;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressIterator;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.address.AddressSetView;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionIterator;
import ghidra.program.model.listing.FunctionManager;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.InstructionIterator;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.symbol.Reference;
import ghidra.program.model.symbol.ReferenceManager;
import ghidra.program.model.symbol.SourceType;
import ghidra.program.model.symbol.Symbol;
import ghidra.program.model.symbol.SymbolIterator;
import ghidra.program.model.symbol.SymbolTable;
import ghidra.util.task.TaskMonitor;

import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.File;
import java.io.FileOutputStream;
import java.io.FileReader;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

public class mm3a_export_index extends GhidraScript {

    private static final int DECOMPILE_TIMEOUT_SEC = 15;
    private static final int MAX_DISASM_INSNS_PER_FUNC = 800;

    private static class SeedMeta {
        final long addr;
        final String name;
        final String kind;
        final boolean isFuncEntry;
        final String detail;

        SeedMeta(long addr, String name, String kind, boolean isFuncEntry, String detail) {
            this.addr = addr;
            this.name = name;
            this.kind = kind;
            this.isFuncEntry = isFuncEntry;
            this.detail = detail;
        }
    }

    private static class FuncRecord {
        final long addr;
        final long endAddr;
        final long size;
        final String name;
        final String signature;
        final String cCode;
        final String disasm;
        final List<Long> callers;
        final List<Long> callees;
        final boolean decompileOk;

        FuncRecord(
            long addr,
            long endAddr,
            long size,
            String name,
            String signature,
            String cCode,
            String disasm,
            List<Long> callers,
            List<Long> callees,
            boolean decompileOk
        ) {
            this.addr = addr;
            this.endAddr = endAddr;
            this.size = size;
            this.name = name;
            this.signature = signature;
            this.cCode = cCode;
            this.disasm = disasm;
            this.callers = callers;
            this.callees = callees;
            this.decompileOk = decompileOk;
        }
    }

    @Override
    protected void run() throws Exception {
        String[] args = getScriptArgs();
        if (args.length < 2) {
            throw new IllegalArgumentException(
                "Usage: mm3a_export_index.java <output.jsonl> <seed_symbols.tsv>"
            );
        }
        File outFile = new File(args[0]);
        File seedFile = new File(args[1]);
        long t0 = System.currentTimeMillis();

        List<SeedMeta> seeds = loadSeeds(seedFile);
        reconcileCanonicalFunctionNames(seeds);
        normalizeBluetrumFunctions();

        List<Function> allFuncs = collectFunctions();
        int threads = Math.min(8, Math.max(2, Runtime.getRuntime().availableProcessors()));
        println(
            String.format(
                "[mm3a_export_index] Decompiling %d functions across %d threads...",
                allFuncs.size(),
                threads
            )
        );

        List<FuncRecord> funcRecords = decompileFunctionsParallel(allFuncs, threads);

        int decompileOkCount = 0;
        int decompileFailCount = 0;
        int xrefCount = 0;
        int symbolCount = 0;

        File parent = outFile.getParentFile();
        if (parent != null && !parent.exists()) {
            parent.mkdirs();
        }

        try (BufferedWriter writer = new BufferedWriter(
            new OutputStreamWriter(new FileOutputStream(outFile), StandardCharsets.UTF_8),
            1 << 16
        )) {
            for (FuncRecord rec : funcRecords) {
                if (rec.decompileOk) {
                    decompileOkCount++;
                } else {
                    decompileFailCount++;
                }
                writeFunctionJson(writer, rec);
            }

            xrefCount = exportXrefs(writer);
            symbolCount = exportSymbols(writer, seeds, funcRecords);

            long elapsedMs = System.currentTimeMillis() - t0;
            writeMetaJson(
                writer,
                funcRecords.size(),
                decompileOkCount,
                decompileFailCount,
                xrefCount,
                symbolCount,
                elapsedMs
            );
        }

        println(
            String.format(
                "[mm3a_export_index] Exported %d functions (%d decompiled, %d failed), %d xrefs, %d symbols in %.2fs -> %s",
                funcRecords.size(),
                decompileOkCount,
                decompileFailCount,
                xrefCount,
                symbolCount,
                (System.currentTimeMillis() - t0) / 1000.0,
                outFile.getAbsolutePath()
            )
        );
    }

    private List<SeedMeta> loadSeeds(File seedFile) throws Exception {
        List<SeedMeta> out = new ArrayList<>();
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
                String detail = parts.length >= 5 ? parts[4].trim() : "";
                out.add(new SeedMeta(addr, name, kind, isFunc, detail));
            }
        }
        return out;
    }

    private void reconcileCanonicalFunctionNames(List<SeedMeta> seeds) throws Exception {
        FunctionManager fm = currentProgram.getFunctionManager();
        Memory mem = currentProgram.getMemory();
        for (SeedMeta seed : seeds) {
            if (!seed.isFuncEntry) {
                continue;
            }
            Address addr = toAddr(seed.addr);
            if (!mem.contains(addr)) {
                continue;
            }
            Function fn = fm.getFunctionAt(addr);
            if (fn == null) {
                if (getInstructionAt(addr) == null) {
                    disassemble(addr);
                }
                fn = createFunction(addr, seed.name);
            }
            if (fn != null && !seed.name.equals(fn.getName())) {
                try {
                    fn.setName(seed.name, SourceType.USER_DEFINED);
                } catch (Exception ex) {
                    // Preserve existing name if collision occurs.
                }
            }
        }
    }

    private void normalizeBluetrumFunctions() {
        FunctionManager fm = currentProgram.getFunctionManager();
        Memory mem = currentProgram.getMemory();
        Listing listing = currentProgram.getListing();
        List<Function> all = collectFunctions();
        for (Function fn : all) {
            if (fn.hasNoReturn()) {
                fn.setNoReturn(false);
            }
            // Attach contiguous post-Bluetrum-custom-opcode instructions not owned by any other function.
            try {
                Address maxAddr = fn.getBody().getMaxAddress();
                Address gapStart = maxAddr.add(1);
                if (!mem.contains(gapStart) || listing.getInstructionAt(gapStart) != null) {
                    continue;
                }
                int half = mem.getShort(gapStart) & 0xFFFF;
                if (half == 0 || half == 0xFFFF) {
                    continue;
                }
                int step = ((half & 0x3) == 0x3) ? 4 : 2;
                Address afterGap = gapStart.add(step);
                Instruction nextInsn = listing.getInstructionAt(afterGap);
                if (nextInsn == null || fm.getFunctionContaining(afterGap) != null) {
                    continue;
                }
                AddressSet extra = new AddressSet(fn.getBody());
                Address cur = afterGap;
                for (int i = 0; i < 64; i++) {
                    Instruction insn = listing.getInstructionAt(cur);
                    if (insn == null || fm.getFunctionContaining(cur) != null) {
                        break;
                    }
                    extra.addRange(insn.getMinAddress(), insn.getMaxAddress());
                    if (insn.getFlowType().isTerminal()) {
                        break;
                    }
                    cur = cur.add(insn.getLength());
                }
                fn.setBody(extra);
            } catch (Exception ex) {
                // Keep original function body if expansion hits boundary/overlap.
            }
        }
    }

    private List<Function> collectFunctions() {
        List<Function> funcs = new ArrayList<>();
        FunctionIterator it = currentProgram.getFunctionManager().getFunctions(true);
        while (it.hasNext() && !monitor.isCancelled()) {
            funcs.add(it.next());
        }
        return funcs;
    }

    private List<FuncRecord> decompileFunctionsParallel(List<Function> funcs, int numThreads) throws Exception {
        if (funcs.isEmpty()) {
            return new ArrayList<>();
        }
        int actualThreads = Math.min(numThreads, funcs.size());
        List<List<Function>> shards = new ArrayList<>(actualThreads);
        for (int i = 0; i < actualThreads; i++) {
            shards.add(new ArrayList<>());
        }
        for (int i = 0; i < funcs.size(); i++) {
            shards.get(i % actualThreads).add(funcs.get(i));
        }

        ExecutorService pool = Executors.newFixedThreadPool(actualThreads);
        try {
            List<Future<List<FuncRecord>>> futures = new ArrayList<>(actualThreads);
            for (List<Function> shard : shards) {
                Callable<List<FuncRecord>> worker = () -> decompileShard(shard);
                futures.add(pool.submit(worker));
            }
            List<FuncRecord> merged = new ArrayList<>(funcs.size());
            for (Future<List<FuncRecord>> fut : futures) {
                merged.addAll(fut.get());
            }
            merged.sort(Comparator.comparingLong(r -> r.addr));
            return merged;
        } finally {
            pool.shutdownNow();
        }
    }

    private List<FuncRecord> decompileShard(List<Function> shard) {
        List<FuncRecord> out = new ArrayList<>(shard.size());
        DecompInterface decomp = new DecompInterface();
        DecompileOptions opts = new DecompileOptions();
        decomp.setOptions(opts);
        decomp.toggleCCode(true);
        decomp.toggleSyntaxTree(false);
        decomp.setSimplificationStyle("decompile");
        boolean opened = decomp.openProgram(currentProgram);
        Listing listing = currentProgram.getListing();

        try {
            for (Function fn : shard) {
                if (monitor.isCancelled()) {
                    break;
                }
                long addr = fn.getEntryPoint().getOffset();
                long endAddr = fn.getBody().getMaxAddress().getOffset() + 1;
                long size = fn.getBody().getNumAddresses();
                String name = fn.getName();
                String sig = fn.getSignature().getPrototypeString();

                String cCode = "";
                boolean ok = false;
                if (opened) {
                    try {
                        DecompileResults res = decomp.decompileFunction(fn, DECOMPILE_TIMEOUT_SEC, TaskMonitor.DUMMY);
                        if (res != null && res.decompileCompleted() && res.getDecompiledFunction() != null) {
                            String rawC = res.getDecompiledFunction().getC();
                            if (rawC != null) {
                                cCode = rawC.trim();
                                ok = true;
                            }
                        } else if (res != null && res.getErrorMessage() != null) {
                            cCode = "/* Decompile failed: " + res.getErrorMessage().trim() + " */";
                        }
                    } catch (Exception ex) {
                        cCode = "/* Decompile exception: " + ex.getMessage() + " */";
                    }
                }

                String disasm = extractCompactDisasm(listing, fn);
                List<Long> callers = collectRelatedFuncAddrs(fn.getCallingFunctions(TaskMonitor.DUMMY));
                List<Long> callees = collectRelatedFuncAddrs(fn.getCalledFunctions(TaskMonitor.DUMMY));

                out.add(new FuncRecord(addr, endAddr, size, name, sig, cCode, disasm, callers, callees, ok));
            }
        } finally {
            decomp.dispose();
        }
        return out;
    }

    private static String extractCompactDisasm(Listing listing, Function fn) {
        StringBuilder sb = new StringBuilder();
        InstructionIterator it = listing.getInstructions(fn.getBody(), true);
        int count = 0;
        while (it.hasNext()) {
            Instruction insn = it.next();
            if (count >= MAX_DISASM_INSNS_PER_FUNC) {
                sb.append("; ... truncated after ").append(MAX_DISASM_INSNS_PER_FUNC).append(" instructions");
                break;
            }
            if (count > 0) {
                sb.append('\n');
            }
            sb.append(String.format("0x%08x: ", insn.getAddress().getOffset()));
            try {
                byte[] b = insn.getBytes();
                for (byte value : b) {
                    sb.append(String.format("%02x", value & 0xFF));
                }
                if (b.length == 2) {
                    sb.append("    ");
                }
            } catch (Exception ex) {
                sb.append("????????");
            }
            sb.append("  ").append(insn.toString());
            count++;
        }
        return sb.toString();
    }

    private static List<Long> collectRelatedFuncAddrs(Set<Function> related) {
        TreeSet<Long> sorted = new TreeSet<>();
        if (related != null) {
            for (Function f : related) {
                if (f != null && f.getEntryPoint() != null) {
                    sorted.add(f.getEntryPoint().getOffset());
                }
            }
        }
        return new ArrayList<>(sorted);
    }

    private int exportXrefs(BufferedWriter writer) throws Exception {
        ReferenceManager rm = currentProgram.getReferenceManager();
        FunctionManager fm = currentProgram.getFunctionManager();
        AddressIterator srcIter = rm.getReferenceSourceIterator(currentProgram.getMemory(), true);
        int count = 0;
        while (srcIter.hasNext() && !monitor.isCancelled()) {
            Address fromAddr = srcIter.next();
            Reference[] refs = rm.getReferencesFrom(fromAddr);
            if (refs == null || refs.length == 0) {
                continue;
            }
            Function fromFunc = fm.getFunctionContaining(fromAddr);
            Long fromFuncAddr = (fromFunc != null) ? fromFunc.getEntryPoint().getOffset() : null;
            for (Reference ref : refs) {
                Address toAddr = ref.getToAddress();
                if (toAddr == null || !toAddr.isMemoryAddress()) {
                    continue;
                }
                String refType = ref.getReferenceType().getName();
                writer.write("{\"t\":\"xref\",\"from\":");
                writer.write(Long.toString(fromAddr.getOffset()));
                writer.write(",\"from_func\":");
                writer.write(fromFuncAddr != null ? Long.toString(fromFuncAddr) : "null");
                writer.write(",\"to\":");
                writer.write(Long.toString(toAddr.getOffset()));
                writer.write(",\"ref_type\":");
                writeJsonString(writer, refType);
                writer.write("}\n");
                count++;
            }
        }
        return count;
    }

    private int exportSymbols(BufferedWriter writer, List<SeedMeta> seeds, List<FuncRecord> funcs) throws Exception {
        int count = 0;
        Map<String, Boolean> seen = new HashMap<>();

        for (SeedMeta seed : seeds) {
            String key = seed.addr + "|" + seed.name + "|" + seed.kind;
            if (seen.putIfAbsent(key, Boolean.TRUE) == null) {
                writeSymbolJson(writer, seed.addr, seed.name, seed.kind, seed.detail);
                count++;
            }
        }

        for (FuncRecord fn : funcs) {
            String kind = fn.name.startsWith("stock_") ? "ld_symbol" : "auto_func";
            String key = fn.addr + "|" + fn.name + "|" + kind;
            if (seen.putIfAbsent(key, Boolean.TRUE) == null) {
                writeSymbolJson(writer, fn.addr, fn.name, kind, fn.signature);
                count++;
            }
        }

        SymbolTable symTable = currentProgram.getSymbolTable();
        SymbolIterator symIt = symTable.getAllSymbols(true);
        while (symIt.hasNext() && !monitor.isCancelled()) {
            Symbol sym = symIt.next();
            Address a = sym.getAddress();
            if (a == null || !a.isMemoryAddress() || sym.isDynamic()) {
                continue;
            }
            String name = sym.getName();
            String kind = "ghidra_label";
            String key = a.getOffset() + "|" + name + "|" + kind;
            if (seen.putIfAbsent(key, Boolean.TRUE) == null) {
                writeSymbolJson(writer, a.getOffset(), name, kind, "");
                count++;
            }
        }
        return count;
    }

    private static void writeFunctionJson(BufferedWriter writer, FuncRecord rec) throws Exception {
        writer.write("{\"t\":\"func\",\"addr\":");
        writer.write(Long.toString(rec.addr));
        writer.write(",\"end_addr\":");
        writer.write(Long.toString(rec.endAddr));
        writer.write(",\"size\":");
        writer.write(Long.toString(rec.size));
        writer.write(",\"name\":");
        writeJsonString(writer, rec.name);
        writer.write(",\"signature\":");
        writeJsonString(writer, rec.signature);
        writer.write(",\"c_code\":");
        writeJsonString(writer, rec.cCode);
        writer.write(",\"disasm\":");
        writeJsonString(writer, rec.disasm);
        writer.write(",\"callers\":");
        writeLongList(writer, rec.callers);
        writer.write(",\"callees\":");
        writeLongList(writer, rec.callees);
        writer.write(",\"decompile_ok\":");
        writer.write(rec.decompileOk ? "1" : "0");
        writer.write("}\n");
    }

    private static void writeSymbolJson(BufferedWriter writer, long addr, String name, String kind, String detail) throws Exception {
        writer.write("{\"t\":\"sym\",\"addr\":");
        writer.write(Long.toString(addr));
        writer.write(",\"name\":");
        writeJsonString(writer, name);
        writer.write(",\"kind\":");
        writeJsonString(writer, kind);
        writer.write(",\"detail\":");
        writeJsonString(writer, detail);
        writer.write("}\n");
    }

    private void writeMetaJson(
        BufferedWriter writer,
        int funcCount,
        int decompileOkCount,
        int decompileFailCount,
        int xrefCount,
        int symbolCount,
        long exportMs
    ) throws Exception {
        String ghidraVer = Application.getApplicationVersion();
        String langId = currentProgram.getLanguageID().getIdAsString();
        writer.write("{\"t\":\"meta\",\"ghidra_version\":");
        writeJsonString(writer, ghidraVer);
        writer.write(",\"language_id\":");
        writeJsonString(writer, langId);
        writer.write(",\"function_count\":");
        writer.write(Integer.toString(funcCount));
        writer.write(",\"decompile_ok_count\":");
        writer.write(Integer.toString(decompileOkCount));
        writer.write(",\"decompile_fail_count\":");
        writer.write(Integer.toString(decompileFailCount));
        writer.write(",\"xref_count\":");
        writer.write(Integer.toString(xrefCount));
        writer.write(",\"symbol_count\":");
        writer.write(Integer.toString(symbolCount));
        writer.write(",\"export_ms\":");
        writer.write(Long.toString(exportMs));
        writer.write("}\n");
    }

    private static void writeLongList(BufferedWriter writer, List<Long> items) throws Exception {
        writer.write('[');
        for (int i = 0; i < items.size(); i++) {
            if (i > 0) {
                writer.write(',');
            }
            writer.write(Long.toString(items.get(i)));
        }
        writer.write(']');
    }

    private static void writeJsonString(BufferedWriter writer, String s) throws Exception {
        writer.write('"');
        if (s != null) {
            for (int i = 0; i < s.length(); i++) {
                char c = s.charAt(i);
                switch (c) {
                    case '"':  writer.write("\\\""); break;
                    case '\\': writer.write("\\\\"); break;
                    case '\b': writer.write("\\b"); break;
                    case '\f': writer.write("\\f"); break;
                    case '\n': writer.write("\\n"); break;
                    case '\r': writer.write("\\r"); break;
                    case '\t': writer.write("\\t"); break;
                    default:
                        if (c < 0x20) {
                            writer.write(String.format("\\u%04x", (int) c));
                        } else {
                            writer.write(c);
                        }
                }
            }
        }
        writer.write('"');
    }
}
