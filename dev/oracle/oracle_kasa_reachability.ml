(* Phase 8c oracle (fork E): KaSa's main (core/KaSa_rep/main/KaSa.ml,
   with the body of Export_to_KaSa.Export (A) unsealed, so that the state
   stays a Remanent_state.state; since upstream 9eab3046a KaSa's main is
   the functor KaSaUtil.KaSaUtil, used here as is (Phase 17b)) followed by
   a dump, on stdout, of what the reachability analysis stored in the state
   that KaSa's own outputs do not all show:

   === reachability oracle ===
   ran: true|false                 (a reachability result is stored)
   dead rules / conditionally dead rules / dead agents / conditionally
   dead agents / separating transitions / transition system lengths /
   constraints (the internal constraints list, translated as
   Export.compute_constraints_list does)

   Usage: oracle_kasa_reachability.exe KASA-ARGS... (as KaSa). The Rust
   side is kappa-reachability/tests/oracle_reachability.rs, which prints the
   same dump after running the Rust KaSa (kasa::run_with_oracle_dump). *)

let rec string_of_formula = function
  | Logical_formulae.P s -> s
  | Logical_formulae.NOT f -> "!(" ^ string_of_formula f ^ ")"
  | Logical_formulae.AND (a, b) ->
    "(" ^ string_of_formula a ^ " & " ^ string_of_formula b ^ ")"
  | Logical_formulae.OR (a, b) ->
    "(" ^ string_of_formula a ^ " | " ^ string_of_formula b ^ ")"
  | Logical_formulae.IMPLY (a, b) ->
    "(" ^ string_of_formula a ^ " => " ^ string_of_formula b ^ ")"
  | Logical_formulae.True -> "T"
  | Logical_formulae.False -> "F"

let string_of_direction = function
  | Public_data.Direct_rule -> "direct"
  | Public_data.Reverse_rule -> "reverse"
  | Public_data.Both_directions -> "both"
  | Public_data.Dummy_rule_direction -> "dummy"
  | Public_data.Variable -> "variable"

let string_of_rule r =
  Printf.sprintf "%d|%s|%s|%s|%b|%s" r.Public_data.rule_id
    r.Public_data.rule_label r.Public_data.rule_ast
    (string_of_direction r.Public_data.rule_direction)
    r.Public_data.rule_hidden
    (Loc.to_string r.Public_data.rule_position)

let string_of_agent_kind a =
  Printf.sprintf "%d|%s|%s" a.Public_data.agent_id a.Public_data.agent_ast
    (String.concat ";" (List.map (fun (l, _) -> Loc.to_string l) a.Public_data.agent_position))

let string_of_opt f = function None -> "-" | Some x -> f x

let string_of_binding = function
  | Site_graphs.KaSa_site_graph.Free -> "free"
  | Site_graphs.KaSa_site_graph.Wildcard -> "?"
  | Site_graphs.KaSa_site_graph.Bound_to_unknown -> "_"
  | Site_graphs.KaSa_site_graph.Binding_type (a, s) -> a ^ "." ^ s
  | Site_graphs.KaSa_site_graph.Bound_to i ->
    string_of_int (Site_graphs.KaSa_site_graph.int_of_bond_index i)

let string_of_site_graph l =
  String.concat ","
    (List.map
       (fun (name, interface) ->
         name ^ "("
         ^ String.concat " "
             (List.rev
                (Wrapped_modules.LoggedStringMap.fold
                   (fun site (int, bind, counter) acc ->
                     Printf.sprintf "%s{%s}[%s]{%s}" site
                       (string_of_opt (fun x -> x) int)
                       (string_of_opt string_of_binding bind)
                       (string_of_opt
                          (fun (a, b) ->
                            string_of_opt string_of_int a ^ ".."
                            ^ string_of_opt string_of_int b)
                          counter)
                     :: acc)
                   interface []))
         ^ ")")
       l)

let dump_oracle state =
  let p fmt = Printf.printf fmt in
  let () = Format.pp_print_flush Format.std_formatter () in
  let () = flush stdout in
  p "=== reachability oracle ===\n";
  p "ran: %b\n" (Remanent_state.get_reachability_result state <> None);
  let opt name f = function
    | None -> p "%s: none\n" name
    | Some l ->
      p "%s: %d\n" name (List.length l);
      List.iter (fun x -> p "  %s\n" (f x)) l
  in
  opt "dead rules" string_of_rule (Remanent_state.get_dead_rules state);
  opt "conditionally dead rules"
    (fun (r, f) -> string_of_rule r ^ " if " ^ string_of_formula f)
    (Remanent_state.get_conditionally_dead_rules state);
  opt "dead agents" string_of_agent_kind (Remanent_state.get_dead_agents state);
  opt "conditionally dead agents"
    (fun (a, f) -> string_of_agent_kind a ^ " if " ^ string_of_formula f)
    (Remanent_state.get_conditionally_dead_agents state);
  opt "separating transitions"
    (fun (r, l) ->
      string_of_rule r ^ " : "
      ^ String.concat ";" (List.map (fun (a, b) -> a ^ "->" ^ b) l))
    (Remanent_state.get_separating_transitions state);
  opt "transition system lengths" string_of_int
    (Remanent_state.get_transition_system_length state);
  opt "constraints"
    (fun (domain, lemmas) ->
      domain ^ " ("
      ^ string_of_int (List.length lemmas)
      ^ ")"
      ^ String.concat ""
          (List.map
             (fun lem ->
               let hyp = Public_data.get_hyp lem in
               let refine = Public_data.get_refinement lem in
               let _, hyp =
                 Ckappa_site_graph.site_graph_to_list
                   Exception.empty_exceptions_caught_and_uncaught
                   (Site_graphs.KaSa_site_graph.get_string_version hyp)
               in
               let _, refine =
                 Ckappa_site_graph.site_graph_list_to_list
                   Exception.empty_exceptions_caught_and_uncaught refine
               in
               "\n    " ^ string_of_site_graph hyp ^ " =>"
               ^ String.concat " v"
                   (List.map
                      (fun (g, f) ->
                        " [" ^ string_of_site_graph g ^ "]"
                        ^ string_of_opt string_of_formula f)
                      refine))
             lemmas))
    (Remanent_state.get_internal_constraint_list state);
  flush stdout

let main () =
  let start_time = Sys.time () in
  let errors = Exception.empty_exceptions_caught_and_uncaught in
  let _, parameters, _ = Get_option.get_option errors in
  let module A =
    (val Domain_selection.select_domain
           ~reachability_parameters:
             (Remanent_parameters.get_reachability_analysis_parameters
                parameters)
           ())
  in
  (* the body of Export_to_KaSa.Export (export_to_KaSa.ml), unsealed *)
  let module Export_to_KaSa = struct
      include Export.Export (A)

      let init ?files () =
        init ?files ~called_from:Remanent_parameters_sig.KaSa ()

      let get_contact_map = get_contact_map
      let dump_contact_map = dump_contact_map
      let get_internal_contact_map = get_internal_contact_map
      let get_influence_map = get_internal_influence_map
      let get_local_influence_map = get_local_internal_influence_map
      let get_scc_decomposition = get_internal_scc_decomposition
      let get_constraint_list = get_internal_constraint_list
      let output_internal_contact_map = output_internal_contact_map
      let output_influence_map = output_internal_influence_map
      let output_local_influence_map = output_local_internal_influence_map
      let output_constraint_list = output_internal_constraint_list
      let output_scc_decomposition = dump_internal_scc_decomposition
      let empty_constraint_list = []
      let enable_rule = enable_rule
      let disable_rule = disable_rule
      let enable_rule_index = enable_rule_index
      let disable_rule_index = disable_rule_index
      let summarize_from_ast = summarize_from_ast
      let dump_summary = dump_summary
      let add_rule = add_rule
      let add_init = add_init

      let patch ?do_not_restart_fixpoint_computation ?debug ?do_we_show_title
          ~patch_file_name =
        patch ?do_not_restart_fixpoint_computation ?debug ?do_we_show_title
          ?compil:None ~patch_file_name ~called_from:Remanent_parameters_sig.KaSa
  end in
  let state = Export_to_KaSa.init () in
  let state =
    if Remanent_parameters.get_compute_symmetries parameters then
      fst (Export_to_KaSa.get_env state)
    else
      state
  in
  let module KaSaUtil = KaSaUtil.KaSaUtil (Export_to_KaSa) in
  let state = KaSaUtil.print_analysis_result start_time state in
  dump_oracle state

let () = main ()
