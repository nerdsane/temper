// refused: ModuleInputNotItsContract
// A module call's input is its contract's input type, or the variant of its record's Ask whose payload is: here a variant
// around a record of other fields, which no call could be given as the module's declared input (DST findings 195).
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type Status = | Asked
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = AskWork({ m: int }) | AskNothing({ why: str })
  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "add", from: FirstMove }]
  pure def add_guard(i: NoInput, c: Ctx): bool = true
  pure def add_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Asked },
    follow: [RunModule({ mod: "tell", input: AskWork({ m: 1 }), paths: no_module_paths })], // here 46 naming tell
  }
}

module app {
  import temper.* from "./temper"
  import entry_record as entry_record

  type TellIn = { n: int }
  type TellOut = bool
  pure val modules: List[ModuleDecl] = [
    {
      name: "tell", source_hash: "1e691d548772624cb143e7fb76aa9558c7f68128de4654c364d74b793769f75c", form: PureModule, input: "TellIn", answer: "TellOut",
      constraints: [],
    },
  ]
}
