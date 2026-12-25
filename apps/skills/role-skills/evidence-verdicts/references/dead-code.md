# Dead-code verdict

For deciding whether code, a config key or a rule is dead and may be deleted. The verdict leads to a removal PR, and a wrong `dead` deletes code that is running in production. So the evidence has to be "a search confirmed that 0 places read it"; "it seems unused" is not accepted. The job ends at the verdict and its evidence: do not change code or open a PR.

## Verdict values

| Verdict | Condition |
|---|---|
| `dead` | 0 reading references (for a config, 0 places that read the field). And evidence confirms that deleting it does not change behaviour |
| `live` | A read, an execution or a registration is confirmed in at least one place. Cite that location in the evidence |
| `uncertain` | Neither was proven. State what was checked and what is uncertain |

- With no evidence to cite, it is `uncertain`. The default under doubt must not be `dead`.
- Something whose deletion changes behaviour cannot be `dead`. "The description is stale" and "the code is dead" are different statements. Even if people regard it as an old rule, code on an execution path is `live`. A stale value that is still executed is `live`.
- One verdict per target. Two constants in the same file can differ: one only defined, one read. Do not judge by file or by block.

## Dead code that tools miss

Reachability tools (Go's `deadcode`, for example) miss what is dead by meaning. A struct filled by reflection, like a yaml config, counts as "used" for the tool.

```go
type ShippingConfig struct {
    FreeThreshold int32 `yaml:"free_threshold"` // some code reads it
    GiftWrap      bool  `yaml:"gift_wrap"`      // filled, but no code reads it
}
```

If `GiftWrap` appears in the whole codebase only on its definition line, it is a dead setting that is filled and thrown away, even when the yaml holds a value. This is caught only by following references. A tool not reporting it is not evidence of `live`. Use tool output as supporting evidence.

## Order of checks

The weight of each step depends on the kind of target.

1. Count the reading references: all references minus definitions and declarations. For a function or method these are call sites, for a constant or variable uses, for a struct field reads of `.FieldName`. A reference at the definition only is a strong `dead` signal.
2. For a config key, find the struct field it maps to (the yaml tag) and the code that reads that field. Also check whether the real behaviour has moved to a hard-coded constant. If the constant is the real behaviour and the yaml is a leftover, the yaml block and its field are the removal targets.
3. For a rule or a handler, check whether its constructor is registered in any chain. A method called only through an interface does not show up in a search for direct call sites. Do not give `dead` on 0 call sites; decide by registration. In no chain: `dead`. In at least one chain: `live`.
4. If there is a static analysis tool, run it and attach the output as supporting evidence.
5. For code tied to an experiment flag, check whether the experiment has ended. If you are not sure, leave 「실험 X 상태 미확인」 in the evidence and give the conservative verdict.
6. When leaning to `dead`, assume the removal. If a reference remains that would break compilation once it is deleted, it is `live`.

## Output

For a machine consumer use the shape below. For a person, write the same three verdict values and the evidence as prose.

```json
{"verdicts": [
  {"anchor": {"code_ref": "config/prod/server.yaml", "symbol": "shipping.gift_wrap", "name": "선물 포장 옵션"},
   "verdict": "dead",
   "evidence": ["server.yaml 에 shipping.gift_wrap 정의. ShippingConfig.GiftWrap 을 읽는 곳 검색 결과 0 곳",
                "deadcode: ShippingConfig 미보고. 리플렉션으로 닿는 구조체라 도구로는 가릴 수 없다"],
   "removal_targets": ["config/prod/server.yaml: shipping.gift_wrap 키", "internal/config/shipping.go: GiftWrap 필드"]}
]}
```

- `evidence` is never empty, whatever the verdict. For `live` it holds the reading location; for `uncertain`, what was checked and what was not.
- `removal_targets` is written only for `dead`. Give the exact place to delete per file, and group what is one unit by meaning (a yaml block and the struct or field that exists only for it). The next step deletes from this alone, so it must not be ambiguous.
