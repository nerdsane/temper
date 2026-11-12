// refused: OwnIdRead
// A module call's input holds the move's own id only as it is, the whole input or one whole field of what it asks, and
// never inside an operator: here as text, though another field holds it as it is (the draft for Sesh,
// work/build/SPEC-DRAFT-module-own-id.md).
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type Status = | Asked
  type Row = { status: Status, note: str }
  type Msg = NoMsgs
  type Ask = { said: str, entry: EntryId }
  pure val record: RecordDecl = { name: "Entry", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "add", from: FirstMove }]
  pure def add_guard(i: NoInput, c: Ctx): bool = true
  pure def add_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { status: Asked, note: "" },
    follow: [RunModule({ mod: "tell", input: { said: format("{}", [as_text(own_id(c))]), entry: own_id(c) }, paths: no_paths })], // here 76 naming own_id
  }
}

module app {
  import temper.* from "./temper"
  import entry_record as entry_record

  type EntryId = Id
  type TellIn = { said: str, entry: EntryId }
  type TellOut = bool
  pure val modules: List[ModuleDecl] = [
    {
      name: "tell", source_hash: "1e691d548772624cb143e7fb76aa9558c7f68128de4654c364d74b793769f75c", form: PureModule, input: "TellIn", answer: "TellOut",
      constraints: [],
    },
  ]
}
