module View exposing (mainWidthClass, view)

import Html exposing (..)
import Html.Attributes exposing (class)
import Html.Events exposing (onClick)
import Time
import Helpers exposing (..)
import Types exposing (..)
import View.Board exposing (viewBoard)
import View.Bracket exposing (viewBracket)
import View.List exposing (viewList)
import View.Pools exposing (viewPools)
import View.Public exposing (viewPublic)
import View.Schedule exposing (viewSchedule)
import View.DangerConfirm exposing (dangerModal)
import View.Flash exposing (flashView)
import View.HeldRequest exposing (heldRequestModal)
import View.Standings exposing (viewStandings)
import View.Teams exposing (viewTeams)


view : Model -> Html Msg
view model =
    if model.public then
        viewPublicShell model

    else
        viewAdmin model


{-| Read-only public shell: no admin header, no tabs, no controls. -}
viewPublicShell : Model -> Html Msg
viewPublicShell model =
    div []
        [ header []
            [ h1 [] [ text "🏸 Fou du ", span [ class "accent" ] [ text "Volant" ] ] ]
        , main_ [ class "wide" ]
            [ case model.sel of
                Just s ->
                    viewPublic model.now model.zone s

                Nothing ->
                    div [ class "panel" ] [ p [ class "muted" ] [ text "Chargement…" ] ]
            ]
        ]


viewAdmin : Model -> Html Msg
viewAdmin model =
    div []
        [ header []
            [ h1 [] [ text "🏸 Fou du ", span [ class "accent" ] [ text "Volant" ] ]
            , case model.sel of
                Just _ ->
                    button [ class "secondary", onClick CloseT ] [ text "← Tournois" ]

                Nothing ->
                    text ""
            ]
        , main_ [ class (mainWidthClass (Maybe.map .step model.sel)) ]
            [ case model.err of
                Just e ->
                    div [ class "panel err" ] [ text e ]

                Nothing ->
                    text ""
            , case model.notice of
                Just notice ->
                    div [ class "panel muted" ] [ text notice ]

                Nothing ->
                    text ""
            , case model.sel of
                Just s ->
                    div []
                        [ viewTournament model.showPast model.now model.zone s
                        , heldRequestModal s
                        ]

                Nothing ->
                    viewList model
            ]
        , dangerModal model.danger
        , flashView model.flash
        ]



{-| Courts, forecast and bracket need the whole screen width; other steps keep a readable column. -}
mainWidthClass : Maybe Step -> String
mainWidthClass step =
    case step of
        Just StepBoard ->
            "wide"

        Just StepSchedule ->
            "wide"

        Just StepFinals ->
            "wide"

        _ ->
            ""


viewTournament : Bool -> Time.Posix -> Time.Zone -> Sel -> Html Msg
viewTournament showPast now zone s =
    let
        names =
            teamNames s.view.teams

        content =
            case s.step of
                StepTeams ->
                    viewTeams s

                StepPools ->
                    viewPools s

                StepBoard ->
                    viewBoard now zone showPast s names

                StepSchedule ->
                    viewSchedule False now zone s

                StepFinals ->
                    viewBracket s

                StepRanking ->
                    viewStandings s
    in
    div []
        [ div [ class "panel" ]
            [ h2 [] [ text s.view.name, text " ", span [ class "pill" ] [ text (phaseLabel s.view.phase) ] ]
            , p [ class "muted" ]
                [ text (plural (List.length s.view.teams) "équipe" "équipes" ++ " · ")
                , text (plural (List.length s.view.courts) "terrain" "terrains")
                ]
            ]
        , stepper s.step
        , content
        ]


stepper : Step -> Html Msg
stepper active =
    let
        item st label =
            button
                [ class
                    (if st == active then
                        "step active"

                     else
                        "step"
                    )
                , onClick (GoStep st)
                ]
                [ text label ]
    in
    div [ class "stepper" ]
        [ item StepTeams "1 · Équipes"
        , item StepPools "2 · Poules"
        , item StepBoard "3 · Terrains"
        , item StepSchedule "4 · Prévisionnel"
        , item StepFinals "5 · Finales"
        , item StepRanking "6 · Classement"
        ]


