module View.Teams exposing (editRow, newTeamForm, viewTeams)

import Dict exposing (Dict)
import Html exposing (..)
import Html.Attributes exposing (class, disabled, placeholder, type_, value)
import Html.Events exposing (on, onClick, onInput, onSubmit, preventDefaultOn)
import Json.Decode as D
import Time
import Helpers exposing (..)
import Types exposing (..)


viewTeams : Sel -> Html Msg
viewTeams s =
    div [ class "panel" ]
        [ h2 [] [ text "Équipes" ]
        , case s.view.phase of
            "Draft" ->
                newTeamForm { name = s.newTeamName, player1 = s.newTeam, player2 = s.newTeam2, pool = "" } []

            "PoolPhase" ->
                newTeamForm { name = s.newTeamName, player1 = s.newTeam, player2 = s.newTeam2, pool = s.newTeamPool } s.view.pools

            _ ->
                text ""
        , if s.view.phase == "Draft" then
            importForm s.importText

          else
            text ""
        , if List.isEmpty s.view.teams then
            p [ class "muted" ] [ text "Aucune équipe." ]

          else
            div [] (List.map (teamRow s.teamEdit s.view.phase) s.view.teams)
        , div [ class "row", Html.Attributes.style "margin-top" "1rem" ]
            [ button [ onClick (GoStep StepPools), disabled (List.length s.view.teams < 2) ]
                [ text "Suivant : Poules →" ]
            ]
        , forfeitModal s
        ]



importForm : String -> Html Msg
importForm importText =
    div [ Html.Attributes.style "margin-top" ".5rem" ]
        [ Html.textarea
            [ placeholder "Coller une liste — une équipe par ligne : « Les Aigles ; Alice ; Bob » (joueurs facultatifs)"
            , value importText
            , onInput SetImportText
            , Html.Attributes.rows 4
            , Html.Attributes.style "width" "100%"
            ]
            []
        , div [ class "row" ]
            [ button
                [ class "secondary", onClick ImportList, disabled (String.trim importText == "") ]
                [ text "Importer la liste" ]
            , span [ class "muted", Html.Attributes.style "font-size" ".82rem" ]
                [ text "une équipe par ligne · Équipe ; Joueur 1 ; Joueur 2" ]
            ]
        ]


teamRow : Maybe TeamEditDraft -> String -> Team -> Html Msg
teamRow teamEdit phase t =
    case teamEdit of
        Just d ->
            if d.id == t.id then
                editRow d

            else
                displayRow phase t

        Nothing ->
            displayRow phase t


{-| Inline edit form replacing the team row: name + players + OK/Annuler. -}
editRow : TeamEditDraft -> Html Msg
editRow d =
    Html.form [ class "match row", onSubmit SaveTeamEdit ]
        [ input [ placeholder "Nom d'équipe", value d.name, onInput (\v -> SetTeamEdit { d | name = v }) ] []
        , input [ placeholder "Participant 1", value d.player1, onInput (\v -> SetTeamEdit { d | player1 = v }) ] []
        , input [ placeholder "Participant 2", value d.player2, onInput (\v -> SetTeamEdit { d | player2 = v }) ] []
        , button [ disabled (String.trim d.name == "") ] [ text "OK" ]
        , button [ type_ "button", class "secondary", onClick CancelTeamEdit ] [ text "Annuler" ]
        ]


displayRow : String -> Team -> Html Msg
displayRow phase t =
    let
        players =
            [ t.player1, t.player2 ] |> List.filter (\p -> p /= "") |> String.join " / "

        draft =
            phase == "Draft"

        -- In draft the ✕ deletes the team; afterwards matches exist, so it
        -- declares a forfeit (with confirmation) instead of a hard delete.
        ( cross, title ) =
            if draft then
                ( DeleteTeam t.id, "Supprimer l'équipe" )

            else
                ( AskForfeit t.id, "Déclarer forfait" )
    in
    div [ class "match row team-row", Html.Attributes.style "justify-content" "space-between" ]
        [ div [ class "team-line" ]
            [ span [ Html.Attributes.style "font-weight" "600" ]
                [ text t.name
                , if t.forfeited then
                    span
                        [ class "muted"
                        , Html.Attributes.style "margin-left" ".5rem"
                        , Html.Attributes.style "font-size" ".72rem"
                        , Html.Attributes.style "color" "#c0392b"
                        ]
                        [ text "Forfait" ]

                  else
                    text ""
                ]
            , if players == "" then
                text ""

              else
                span [ class "muted", Html.Attributes.style "font-size" ".82rem" ] [ text players ]
            ]
        , div [ class "row", Html.Attributes.style "gap" "4px" ]
            [ button
                [ class "secondary", Html.Attributes.title "Corriger nom/joueurs", onClick (StartTeamEdit t) ]
                [ text "✎" ]
            , if t.forfeited then
                text ""

              else
                button
                    [ class "secondary", Html.Attributes.title title, onClick cross ]
                    [ text "✕" ]
            ]
        ]


{-| Confirmation overlay before declaring a team forfeited. -}
forfeitModal : Sel -> Html Msg
forfeitModal s =
    case s.confirmForfeit of
        Nothing ->
            text ""

        Just teamId ->
            let
                name =
                    s.view.teams
                        |> List.filter (\t -> t.id == teamId)
                        |> List.head
                        |> Maybe.map .name
                        |> Maybe.withDefault "cette équipe"
            in
            div
                [ Html.Attributes.style "position" "fixed"
                , Html.Attributes.style "inset" "0"
                , Html.Attributes.style "background" "rgba(0,0,0,.5)"
                , Html.Attributes.style "display" "flex"
                , Html.Attributes.style "align-items" "center"
                , Html.Attributes.style "justify-content" "center"
                , Html.Attributes.style "z-index" "1000"
                ]
                [ div [ class "panel", Html.Attributes.style "max-width" "26rem" ]
                    [ h2 [] [ text "Déclarer forfait" ]
                    , p []
                        [ text "Confirmer le forfait de "
                        , strong [] [ text name ]
                        , text " ? Ses matchs non joués seront perdus par forfait (l'adversaire gagne)."
                        ]
                    , div [ class "row", Html.Attributes.style "justify-content" "flex-end" ]
                        [ button [ class "secondary", onClick CancelForfeit ] [ text "Annuler" ]
                        , button [ onClick (ConfirmForfeit teamId) ] [ text "Confirmer le forfait" ]
                        ]
                    ]
                ]


{-| Pools are offered once they are launched: a late team joins one of them. -}
newTeamForm : { name : String, player1 : String, player2 : String, pool : String } -> List PoolV -> Html Msg
newTeamForm draft pools =
    let
        poolMissing =
            not (List.isEmpty pools) && draft.pool == ""
    in
    Html.form [ class "row", onSubmit AddTeam ]
        ([ input [ placeholder "Nom d'équipe", value draft.name, onInput SetNewTeamName ] []
         , input [ placeholder "Participant 1", value draft.player1, onInput SetNewTeam ] []
         , input [ placeholder "Participant 2", value draft.player2, onInput SetNewTeam2 ] []
         ]
            ++ poolPicker draft.pool pools
            ++ [ button [ disabled (String.trim draft.name == "" || poolMissing) ] [ text "+ Équipe" ] ]
        )


poolPicker : String -> List PoolV -> List (Html Msg)
poolPicker chosen pools =
    if List.isEmpty pools then
        []

    else
        [ select [ onInput SetNewTeamPool ]
            (option [ value "", Html.Attributes.selected (chosen == "") ] [ text "Poule…" ]
                :: List.map (\pool -> option [ value pool.id, Html.Attributes.selected (chosen == pool.id) ] [ text pool.name ]) pools
            )
        ]
