module Helpers exposing (..)

import Dict exposing (Dict)
import Http
import Time
import Types exposing (..)


stepFromString : String -> Step
stepFromString s =
    case s of
        "poules" ->
            StepPools

        "terrains" ->
            StepBoard

        "previsionnel" ->
            StepSchedule

        "finales" ->
            StepFinals

        "classement" ->
            StepRanking

        _ ->
            StepTeams


{-| Parse a score input: empty means 0 (e.g. a 21-0 win). -}
parseScore : String -> Maybe Int
parseScore s =
    if String.trim s == "" then
        Just 0

    else
        String.toInt (String.trim s)


{-| Suggested pool count: aim for pools of about 6 teams. -}
suggestPools : Int -> Int
suggestPools teams =
    Basics.max 1 ((teams + 5) // 6)


{-| Why a dispatch started nothing, judged from the board it ran on. -}
dispatchNotice : Board -> DispatchResult -> Maybe String
dispatchNotice board result =
    if not (List.isEmpty result.started) then
        Nothing

    else if result.resting > 0 then
        Just (plural result.resting "match prêt" "matchs prêts" ++ " en attente : équipes au repos")

    else if List.all (\courtPlan -> courtPlan.current /= Nothing) board.courts then
        Just "Aucun terrain libre"

    else
        Just "Aucun match prêt"


{-| Most pools for a team count: every pool needs at least two teams. -}
maxPools : Int -> Int
maxPools teams =
    Basics.max 1 (teams // 2)


{-| Parse the typed pool count and check it suits the team count. -}
poolCount : Int -> String -> Result String Int
poolCount teams raw =
    case String.toInt (String.trim raw) of
        Nothing ->
            Err "nombre de poules invalide"

        Just n ->
            if n < 1 then
                Err "au moins 1 poule"

            else if n > maxPools teams then
                Err (plural (maxPools teams) "poule" "poules" ++ " max pour " ++ plural teams "équipe" "équipes")

            else
                Ok n


{-| Pool letter by index, spreadsheet style: A … Z, AA, AB … ZZ, AAA … -}
poolLabel : Int -> String
poolLabel index =
    let
        letter =
            String.fromChar (Char.fromCode (Char.toCode 'A' + modBy 26 index))
    in
    if index < 26 then
        letter

    else
        poolLabel (index // 26 - 1) ++ letter


{-| A count with its noun; French takes the singular for 0 and 1. -}
plural : Int -> String -> String -> String
plural count singular pluralForm =
    String.fromInt count
        ++ " "
        ++ (if count <= 1 then
                singular

            else
                pluralForm
           )


{-| French label of a tournament phase as sent by the API; unknown values pass through. -}
phaseLabel : String -> String
phaseLabel phase =
    case phase of
        "Draft" ->
            "Préparation"

        "PoolPhase" ->
            "Poules"

        "BracketPhase" ->
            "Phase finale"

        "Finished" ->
            "Terminé"

        _ ->
            phase


{-| Distribute teams round-robin into `n` balanced pools (sizes differ by ≤1). -}
buildPools : Int -> List Team -> List ( String, List String )
buildPools n teams =
    let
        indexed =
            List.indexedMap Tuple.pair teams
    in
    List.range 0 (n - 1)
        |> List.map
            (\k ->
                let
                    members =
                        indexed
                            |> List.filter (\( i, _ ) -> modBy n i == k)
                            |> List.map (\( _, t ) -> t.id)
                in
                ( "Poule " ++ poolLabel k, members )
            )


{-| Deterministic shuffle from an integer seed (minstd LCG keys + sort).
Seed comes from Time.now at click time — Elm has no impure RNG. -}
shuffle : Int -> List a -> List a
shuffle seed items =
    let
        next s =
            modBy 2147483647 (s * 48271)

        step item ( s, acc ) =
            let
                s2 =
                    next s
            in
            ( s2, ( s2, item ) :: acc )

        ( _, keyed ) =
            List.foldl step ( 1 + modBy 2147483645 seed, [] ) items
    in
    keyed |> List.sortBy Tuple.first |> List.map Tuple.second


teamNames : List Team -> Dict String String
teamNames teams =
    Dict.fromList (List.map (\t -> ( t.id, t.name )) teams)


nameOf : Dict String String -> String -> String
nameOf names id =
    Dict.get id names |> Maybe.withDefault (String.left 4 id)


matchLabel : Dict String String -> MatchV -> String
matchLabel names m =
    nameOf names m.teamA ++ " vs " ++ nameOf names m.teamB


findMatch : List MatchV -> String -> Maybe MatchV
findMatch matches id =
    List.filter (\m -> m.id == id) matches |> List.head


{-| Wall-clock "HHhMM" of `base` shifted by `etaMin` minutes, in `zone`. -}
clockAt : Time.Zone -> Time.Posix -> Int -> String
clockAt zone base etaMin =
    let
        p =
            Time.millisToPosix (Time.posixToMillis base + etaMin * 60000)

        pad n =
            String.padLeft 2 '0' (String.fromInt n)
    in
    pad (Time.toHour zone p) ++ "h" ++ pad (Time.toMinute zone p)


{-| Tab shown when a tournament opens: the one named in the link, otherwise
the one the organiser needs in the current phase. -}
openingStep : Maybe Step -> String -> Step
openingStep linked phase =
    case ( linked, phase ) of
        ( Just step, _ ) ->
            step

        ( Nothing, "PoolPhase" ) ->
            StepBoard

        ( Nothing, "BracketPhase" ) ->
            StepBoard

        ( Nothing, "Finished" ) ->
            StepRanking

        ( Nothing, _ ) ->
            StepTeams


stepAfterPhaseChange : String -> String -> Step -> Step
stepAfterPhaseChange previousPhase newPhase step =
    if previousPhase == "Draft" && newPhase == "PoolPhase" then
        StepBoard

    else
        step


canRedoPools : String -> List MatchV -> Bool
canRedoPools phase matches =
    let
        poolMatches =
            List.filter (\m -> m.pool /= Nothing) matches
    in
    phase == "PoolPhase" && not (List.isEmpty poolMatches) && not (List.any (\m -> m.status == "Done") poolMatches)
