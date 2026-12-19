module View.Board exposing (addCourtButton, bwfWarning, closeAfterMatchButton, closeCourtButton, closingNotice, laneStatus, postponeButton, resetMatchButton, restNote, bracketControls, courtPicker, courtQueue, launchButtons, previewNode, viewBoard)

import Dict exposing (Dict)
import Html exposing (..)
import Html.Attributes exposing (class, disabled, placeholder, type_, value)
import Html.Events exposing (on, onClick, onInput, preventDefaultOn)
import Json.Decode as D
import Time
import Helpers exposing (..)
import Types exposing (..)
import View.ScoreForm exposing (scoreForm)




viewBoard : Time.Posix -> Time.Zone -> Bool -> Sel -> Dict String String -> Html Msg
viewBoard now zone showPast s names =
    div [ class "panel" ]
        [ div [ class "row" ]
            [ h2 [] [ text "Terrains" ]
            , button [ onClick Dispatch ] [ text "⟳ Dispatch auto" ]
            , addCourtButton s.view.phase
            , if canRedoPools s.view.phase s.board.matches then
                button [ class "danger", onClick RedoPools ] [ text "Refaire les poules" ]

              else
                text ""
            , button [ class "secondary", onClick ToggleShowPast ]
                [ text
                    (if showPast then
                        "Cacher les matchs passés"

                     else
                        "Afficher les matchs passés"
                    )
                ]
            ]
        , if List.isEmpty s.view.courts then
            p [ class "muted" ] [ text "Aucun terrain configuré." ]

          else
            div [ class "lanes" ] (List.indexedMap (viewLane now zone showPast s names) s.board.courts)
        , viewPending s names
        ]



{-| Lets a hall that frees up mid-event bring one more court into play. -}
addCourtButton : String -> Html Msg
addCourtButton phase =
    if phase == "PoolPhase" || phase == "BracketPhase" then
        button [ class "secondary", onClick AddCourt ] [ text "+ Terrain" ]

    else
        text ""



{-| A court lost mid-event (net broken, hall taken back); the last one stays. -}
closeCourtButton : { phase : String, courtCount : Int } -> ( Int, String ) -> Html Msg
closeCourtButton { phase, courtCount } ( idx, courtId ) =
    if (phase == "PoolPhase" || phase == "BracketPhase") && courtCount > 1 then
        button
            [ class "secondary forfeit-mini"
            , Html.Attributes.title "Fermer ce terrain"
            , onClick (AskDanger (CloseCourtDanger courtId (idx + 1)))
            ]
            [ text "✕" ]

    else
        text ""


{-| Lets the live match end before the court closes; the court takes no new
match meanwhile. -}
closeAfterMatchButton : { phase : String, openCourts : Int, playing : Bool } -> String -> Html Msg
closeAfterMatchButton { phase, openCourts, playing } courtId =
    if (phase == "PoolPhase" || phase == "BracketPhase") && openCourts > 1 && playing then
        button
            [ class "secondary forfeit-mini"
            , Html.Attributes.title "Fermer ce terrain quand son match sera fini"
            , onClick (CloseCourtAfterMatch courtId)
            ]
            [ text "⏏ Après ce match" ]

    else
        text ""


{-| A court set to close after its live match, with the way back. -}
closingNotice : String -> Html Msg
closingNotice courtId =
    span [ class "row", Html.Attributes.style "gap" "4px" ]
        [ span [ class "badge rest" ] [ text "Ferme après ce match" ]
        , button [ class "secondary forfeit-mini", onClick (KeepCourt courtId) ] [ text "↺ Garder" ]
        ]


{-| The next waiting matches the forecast plans on `court`, soonest first. -}
courtQueue : String -> List ForecastCourt -> List ForecastMatch
courtQueue court schedule =
    schedule
        |> List.filter (\forecastCourt -> forecastCourt.court == court)
        |> List.concatMap .matches
        |> List.filter (\forecastMatch -> forecastMatch.status == "Pending")
        |> List.take upcomingPerCourt


upcomingPerCourt : Int
upcomingPerCourt =
    3



{-| One court as a horizontal timeline: completed (left) → current → next →
previews (right). -}
viewLane : Time.Posix -> Time.Zone -> Bool -> Sel -> Dict String String -> Int -> CourtPlan -> Html Msg
viewLane now zone showPast s names idx cp =
    let
        -- Past matches are hidden by default so the live match sits first; the
        -- toggle reveals them on the left.
        completed =
            if showPast then
                s.board.matches
                    |> List.filter (\m -> m.status == "Done" && m.court == Just cp.court)
                    |> List.sortBy (\m -> Maybe.withDefault 0 m.doneOrder)

            else
                []

        currentNode =
            cp.current
                |> Maybe.andThen (findMatch s.board.matches)
                |> Maybe.map (liveNode now s freeCourts names)
                |> maybeList

        -- Courts with nobody playing right now → a prévision can be launched there.
        playingCourts =
            s.board.matches |> List.filter (\m -> m.status == "Playing") |> List.filterMap .court

        freeCourts =
            s.view.courts
                |> List.indexedMap (\i c -> ( i + 1, c ))
                |> List.filter (\( _, c ) -> not (List.member c playingCourts))

        -- Same queue as the Prévisionnel tab, so both tabs tell the same story.
        queue =
            courtQueue cp.court s.schedule
                |> List.filterMap (\fm -> Maybe.map (\m -> ( m, fm.etaMin )) (findMatch s.board.matches fm.id))

        restOf m =
            case cp.next of
                Just sg ->
                    sg.matchId == m.id && sg.needsRest

                Nothing ->
                    False

        queueNodes =
            List.indexedMap
                (\position ( m, etaMin ) ->
                    let
                        eta =
                            "vers " ++ clockAt zone now etaMin
                    in
                    if position == 0 then
                        suggestNode now s freeCourts names cp.court m { matchId = m.id, needsRest = restOf m } eta

                    else
                        previewNode freeCourts cp.court names eta m
                )
                queue

        ( badgeClass, badgeText ) =
            laneStatus
                { playing = cp.current /= Nothing
                , hasQueue = not (List.isEmpty queue)
                , nextNeedsRest = List.head queue |> Maybe.map (Tuple.first >> restOf) |> Maybe.withDefault False
                }

        nodes =
            List.map (doneNode s names) completed ++ currentNode ++ queueNodes

        closing =
            List.member cp.court s.view.closingCourts

        openCourts =
            List.length (List.filter (\court -> not (List.member court s.view.closingCourts)) s.view.courts)

        -- Numbered by the court list, so a court keeps its number on every tab.
        courtIndex =
            s.view.courts
                |> List.indexedMap Tuple.pair
                |> List.filter (\( _, court ) -> court == cp.court)
                |> List.head
                |> Maybe.map Tuple.first
                |> Maybe.withDefault idx
    in
    div [ class "lane" ]
        [ div [ class "lane-head" ]
            [ span [ class "lane-name" ] [ text ("Terrain " ++ String.fromInt (courtIndex + 1)) ]
            , span [ class badgeClass ] [ text badgeText ]
            , if closing then
                closingNotice cp.court

              else
                closeAfterMatchButton { phase = s.view.phase, openCourts = openCourts, playing = cp.current /= Nothing } cp.court
            , closeCourtButton
                { phase = s.view.phase
                , courtCount =
                    if closing then
                        openCourts + 1

                    else
                        openCourts
                }
                ( courtIndex, cp.court )
            ]
        , div [ class "track" ]
            (if List.isEmpty nodes then
                [ p [ class "muted" ] [ text "Aucun match" ] ]

             else
                nodes
            )
        ]


maybeList : Maybe a -> List a
maybeList m =
    case m of
        Just x ->
            [ x ]

        Nothing ->
            []


nodeHead : String -> Html Msg
nodeHead label =
    div [ class "node-head" ] [ text label ]


{-| Display the recorded sets ("21-15  21-10") for a finished match; falls back
to the summed points if no per-set detail is available. -}
setsLabel : MatchV -> String
setsLabel m =
    if List.isEmpty m.sets then
        String.fromInt m.pointsA ++ "-" ++ String.fromInt m.pointsB

    else
        m.sets
            |> List.map (\( a, b ) -> String.fromInt a ++ "-" ++ String.fromInt b)
            |> String.join "  "


doneNode : Sel -> Dict String String -> MatchV -> Html Msg
doneNode s names m =
    let
        ( a, b ) =
            Maybe.withDefault ( String.fromInt m.pointsA, String.fromInt m.pointsB )
                (Dict.get m.id s.scores)

        footer =
            if s.editing == Just m.id then
                scoreForm { matchId = m.id, scores = ( a, b ), submit = Rescore m.id, cancel = Just CancelEdit, layout = "row" }

            else
                div [ class "row" ]
                    (span [ Html.Attributes.style "font-weight" "600" ]
                        [ text
                            (if m.conceded then
                                "Forfait"

                             else
                                setsLabel m
                            )
                        ]
                        :: button [ class "secondary", onClick (EditScore m.id m.pointsA m.pointsB) ] [ text "✎" ]
                        :: (if m.pool == Nothing then
                                [ resetMatchButton m.id ]

                            else
                                []
                           )
                    )
    in
    div [ class "node done" ]
        [ nodeHead "Terminé"
        , div [ class "node-teams" ] [ text (matchLabel names m) ]
        , footer
        , bwfWarning s.view.scoringRule m
        ]


{-| In-box warning when a recorded score does not follow the BWF rules. -}
bwfWarning : ScoringRule -> MatchV -> Html Msg
bwfWarning rule m =
    if m.irregular && rule == Bwf then
        div
            [ class "muted"
            , Html.Attributes.style "font-size" ".68rem"
            , Html.Attributes.style "color" "#c0392b"
            , Html.Attributes.style "margin-top" ".2rem"
            , Html.Attributes.title "Score enregistré tel quel, ne suit pas la règle BWF (21, écart de 2, plafond 30)"
            ]
            [ text "⚠ Score hors BWF" ]

    else
        text ""


liveNode : Time.Posix -> Sel -> List ( Int, String ) -> Dict String String -> MatchV -> Html Msg
liveNode now s freeCourts names m =
    div [ class "node live" ]
        [ nodeHead ("● En cours" ++ chronoLabel now m)
        , div [ class "node-teams" ] [ text (matchLabel names m) ]
        , if List.isEmpty m.sets then
            text ""

          else
            div [ class "muted", Html.Attributes.style "font-size" ".78rem", Html.Attributes.style "margin-bottom" ".25rem" ]
                [ text ("Sets : " ++ setsLabel m) ]
        , scoreEntry s m.id
        , forfeitArea s names m
        , div [ class "forfeit-trigger" ]
            (button
                [ class "secondary forfeit-mini"
                , Html.Attributes.title "Annuler le démarrage : remet le match à jouer et libère le terrain"
                , onClick (UnstartMatch m.id)
                ]
                [ text "↺ Annuler" ]
                :: postponeButton m.id
                :: moveButtons freeCourts m.id
            )
        ]


{-| A team is late: the match leaves its court and goes behind every waiting match. -}
postponeButton : String -> Html Msg
postponeButton matchId =
    button
        [ class "secondary forfeit-mini"
        , Html.Attributes.title "Équipe en retard : le terrain prend le match suivant, celui-ci repasse en fin de file"
        , onClick (PostponeMatch matchId)
        ]
        [ text "⏭ Reporter" ]


{-| Elapsed time since the match's latest start, e.g. " · ⏱ 12 min".
Refreshed by the 3 s board poll; empty when the backend has no start time. -}
chronoLabel : Time.Posix -> MatchV -> String
chronoLabel now m =
    case m.startedAt of
        Just t0 ->
            let
                mins =
                    (Time.posixToMillis now // 1000 - t0) // 60
            in
            if mins < 0 then
                ""

            else if mins < 60 then
                " · ⏱ " ++ String.fromInt mins ++ " min"

            else
                " · ⏱ " ++ String.fromInt (mins // 60) ++ "h" ++ String.padLeft 2 '0' (String.fromInt (modBy 60 mins))

        Nothing ->
            ""


{-| Free courts as one compact select: bracket boxes have a fixed slot height,
so one button per court would overflow onto the next box. -}
courtPicker : String -> (String -> Msg) -> List ( Int, String ) -> Html Msg
courtPicker prompt toMsg freeCourts =
    select [ class "court-picker", onInput toMsg ]
        (option [ value "", Html.Attributes.selected True, disabled True ] [ text prompt ]
            :: List.map
                (\( number, court ) -> option [ value court ] [ text ("T" ++ String.fromInt number) ])
                freeCourts
        )


{-| One "→ T{n}" button per free court: move a live match there (incident,
court freed up). freeCourts excludes courts with a live match, so the match's
own court never shows. -}
moveButtons : List ( Int, String ) -> String -> List (Html Msg)
moveButtons freeCourts matchId =
    List.map
        (\( n, c ) ->
            button
                [ class "secondary forfeit-mini"
                , Html.Attributes.title ("Déplacer ce match sur le terrain " ++ String.fromInt n)
                , onClick (MoveMatch matchId c)
                ]
                [ text ("→ T" ++ String.fromInt n) ]
        )
        freeCourts


{-| Forfeit is rare, so it stays behind a small toggle. Collapsed: a discreet
"Forfait" button. Expanded: two stacked buttons naming the team that *gives up*
(the other wins) plus a cancel. Works before start (no-show) or during play. -}
forfeitArea : Sel -> Dict String String -> MatchV -> Html Msg
forfeitArea s names m =
    if s.forfeitOpen == Just m.id then
        div [ class "forfeit" ]
            [ span [ class "muted forfeit-label" ] [ text "Forfait — qui abandonne ?" ]
            , button [ class "secondary forfeit-btn", onClick (ConcedeMatch m.id m.teamB) ] [ text (nameOf names m.teamA) ]
            , button [ class "secondary forfeit-btn", onClick (ConcedeMatch m.id m.teamA) ] [ text (nameOf names m.teamB) ]
            , button [ class "secondary forfeit-cancel", onClick (ToggleForfeit m.id) ] [ text "Annuler" ]
            ]

    else
        div [ class "forfeit-trigger" ]
            [ button [ class "secondary forfeit-mini", onClick (ToggleForfeit m.id) ] [ text "Forfait" ] ]


suggestNode : Time.Posix -> Sel -> List ( Int, String ) -> Dict String String -> String -> MatchV -> Sugg -> String -> Html Msg
suggestNode now s freeCourts names court m sg eta =
    div [ class "node suggest" ]
        ([ nodeHead
            (if sg.needsRest then
                "Suivant · repos · " ++ eta

             else
                "Suivant · " ++ eta
            )
         , div [ class "node-teams" ] [ text (matchLabel names m) ]
         ]
            ++ (if sg.needsRest then
                    [ restNote ]

                else
                    []
               )
            ++ [ div [ class "row", Html.Attributes.style "gap" "4px", Html.Attributes.style "flex-wrap" "wrap" ]
                    (launchButtons court freeCourts m.id)
               ]
            ++ (if sg.needsRest then
                    [ restArea now s m ]

                else
                    []
               )
            ++ [ forfeitArea s names m ]
        )


{-| Badge of a court: playing, waiting on rested teams, ready, or idle. -}
laneStatus : { playing : Bool, hasQueue : Bool, nextNeedsRest : Bool } -> ( String, String )
laneStatus lane =
    if lane.playing then
        ( "badge live", "En cours" )

    else if lane.hasQueue && lane.nextNeedsRest then
        ( "badge rest", "Repos" )

    else if lane.hasQueue then
        ( "badge free", "Libre" )

    else
        ( "badge idle", "Inactif" )


{-| Why a free court is left empty, and that the organiser may override it. -}
restNote : Html msg
restNote =
    p [ class "rest-note" ]
        [ text "Une équipe sort de jouer : repos conseillé. "
        , strong [] [ text "Démarrer" ]
        , text " quand elles sont prêtes."
        ]


{-| Manual rest pause on a back-to-back suggestion: the operator starts the
pause when the teams leave the court, the chrono counts up (mm:ss), and
"Fin repos" clears it. Volatile Elm state only — mirrors the old app where
rest was operator-driven with a free duration. -}
restArea : Time.Posix -> Sel -> MatchV -> Html Msg
restArea now s m =
    case Dict.get m.id s.rests of
        Just t0 ->
            let
                secs =
                    max 0 (Time.posixToMillis now // 1000 - t0)
            in
            div [ class "row", Html.Attributes.style "gap" "4px" ]
                [ span [ Html.Attributes.style "font-weight" "600" ]
                    [ text ("⏸ " ++ String.fromInt (secs // 60) ++ ":" ++ String.padLeft 2 '0' (String.fromInt (modBy 60 secs))) ]
                , button [ class "secondary forfeit-mini", onClick (EndRest m.id) ] [ text "✓ Fin repos" ]
                ]

        Nothing ->
            div [ class "forfeit-trigger" ]
                [ button [ class "secondary forfeit-mini", onClick (StartRest m.id) ] [ text "⏸ Repos" ] ]


{-| Launch buttons for a prévision: "▶ Démarrer" on this lane's own court when
free, plus "▶ T{n}" for every other free court so a match can be sent elsewhere.
-}
launchButtons : String -> List ( Int, String ) -> String -> List (Html Msg)
launchButtons court freeCourts matchId =
    if List.isEmpty freeCourts then
        [ span [ class "muted", Html.Attributes.style "font-size" ".78rem" ]
            [ text "à la fin du match en cours" ]
        ]

    else
        let
            ( own, others ) =
                List.partition (\( _, c ) -> c == court) freeCourts
        in
        List.map (\( _, c ) -> button [ onClick (StartMatch matchId c) ] [ text "▶ Démarrer" ]) own
            ++ List.map
                (\( n, c ) ->
                    button [ class "secondary", onClick (StartMatch matchId c) ]
                        [ text ("▶ T" ++ String.fromInt n) ]
                )
                others


previewNode : List ( Int, String ) -> String -> Dict String String -> String -> MatchV -> Html Msg
previewNode freeCourts court names eta m =
    div [ class "node preview" ]
        [ nodeHead ("À venir · " ++ eta)
        , div [ class "node-teams" ] [ text (matchLabel names m) ]
        , div [ class "row hover-actions", Html.Attributes.style "gap" "4px", Html.Attributes.style "flex-wrap" "wrap" ]
            (launchButtons court freeCourts m.id)
        ]


{-| Full match controls for a bracket box, mirroring the timeline node:
- Pending  → launch on a free court (▶ T{n}) + forfeit (no-show)
- Playing  → live score entry + forfeit + ↺ annuler (unstart)
- Done     → score + ✎ edit + ↺ reset, with the BWF warning

Reuses the board helpers so the bracket and the timeline stay identical. -}
bracketControls : Sel -> Dict String String -> List ( Int, String ) -> MatchV -> Html Msg
bracketControls s names freeCourts m =
    if m.status == "Done" then
        div []
            [ if s.editing == Just m.id then
                let
                    ( a, b ) =
                        Maybe.withDefault ( String.fromInt m.pointsA, String.fromInt m.pointsB )
                            (Dict.get m.id s.scores)
                in
                scoreForm { matchId = m.id, scores = ( a, b ), submit = Rescore m.id, cancel = Just CancelEdit, layout = "row brk-score" }

              else
                div [ class "row brk-score" ]
                    [ span [ Html.Attributes.style "font-weight" "600" ]
                        [ text
                            (if m.conceded then
                                "Forfait"

                             else
                                setsLabel m
                            )
                        ]
                    , button [ class "secondary", onClick (EditScore m.id m.pointsA m.pointsB) ] [ text "✎" ]
                    , resetMatchButton m.id
                    ]
            , bwfWarning s.view.scoringRule m
            ]

    else if m.status == "Playing" then
        let
            ( a, b ) =
                Maybe.withDefault ( "", "" ) (Dict.get m.id s.scores)
        in
        div []
            [ if List.isEmpty m.sets then
                text ""

              else
                div [ class "muted", Html.Attributes.style "font-size" ".7rem" ] [ text ("Sets : " ++ setsLabel m) ]
            , scoreForm { matchId = m.id, scores = ( a, b ), submit = SubmitScore m.id, cancel = Nothing, layout = "row brk-score" }
            , div [ class "row", Html.Attributes.style "gap" ".25rem", Html.Attributes.style "align-items" "flex-start" ]
                (forfeitArea s names m
                    :: button
                        [ class "secondary forfeit-mini"
                        , Html.Attributes.title "Annuler le démarrage : remet le match à jouer et libère le terrain"
                        , onClick (UnstartMatch m.id)
                        ]
                        [ text "↺" ]
                    :: (if List.isEmpty freeCourts then
                            []

                        else
                            [ courtPicker "→ T…" (MoveMatch m.id) freeCourts ]
                       )
                )
            ]

    else
        div []
            [ div [ class "row brk-score" ]
                (if List.isEmpty freeCourts then
                    [ span [ class "muted", Html.Attributes.style "font-size" ".72rem" ] [ text "terrains occupés" ] ]

                 else
                    [ courtPicker "▶ Lancer sur…" (StartMatch m.id) freeCourts ]
                )
            , forfeitArea s names m
            ]


scoreEntry : Sel -> String -> Html Msg
scoreEntry s matchId =
    let
        ( a, b ) =
            Maybe.withDefault ( "", "" ) (Dict.get matchId s.scores)
    in
    scoreForm { matchId = matchId, scores = ( a, b ), submit = SubmitScore matchId, cancel = Nothing, layout = "row" }


viewPending : Sel -> Dict String String -> Html Msg
viewPending s names =
    let
        -- Matches already placed in a lane (current / next / preview).
        laneIds =
            s.board.courts
                |> List.concatMap
                    (\cp ->
                        maybeList cp.current
                            ++ maybeList (Maybe.map .matchId cp.next)
                            ++ List.map .matchId cp.previews
                    )

        queue =
            s.board.matches
                |> List.filter (\m -> m.status == "Pending" && not (List.member m.id laneIds))

        -- Courts with nobody playing right now (free → can host a queued match).
        playingCourts =
            s.board.matches |> List.filter (\m -> m.status == "Playing") |> List.filterMap .court

        freeCourts =
            s.view.courts
                |> List.indexedMap (\i c -> ( i + 1, c ))
                |> List.filter (\( _, c ) -> not (List.member c playingCourts))
    in
    if List.isEmpty queue then
        text ""

    else
        let
            poolNames =
                Dict.fromList (List.map (\p -> ( p.id, p.name )) s.view.pools)
        in
        div []
            [ h3 [ class "muted" ] [ text "En attente — proposer un terrain" ]
            , div [] (List.map (pendingRow poolNames names freeCourts) queue)
            ]


pendingRow : Dict String String -> Dict String String -> List ( Int, String ) -> MatchV -> Html Msg
pendingRow poolNames names freeCourts m =
    div [ class "match row", Html.Attributes.style "justify-content" "space-between" ]
        [ span []
            [ case m.pool |> Maybe.andThen (\pid -> Dict.get pid poolNames) of
                Just pn ->
                    span [ class "pill", Html.Attributes.style "margin-right" ".4rem" ] [ text pn ]

                Nothing ->
                    text ""
            , text (matchLabel names m)
            ]
        , div [ class "row" ]
            (if List.isEmpty freeCourts then
                [ span [ class "muted", Html.Attributes.style "font-size" ".8rem" ] [ text "terrains occupés" ] ]

             else
                List.map
                    (\( n, c ) ->
                        button [ class "secondary", onClick (StartMatch m.id c) ]
                            [ text ("▶ T" ++ String.fromInt n) ]
                    )
                    freeCourts
            )
        ]


resetMatchButton : String -> Html Msg
resetMatchButton matchId =
    button [ class "secondary", onClick (AskDanger (ResetMatchDanger matchId)), Html.Attributes.title "Réinitialiser ce match" ] [ text "↺" ]
